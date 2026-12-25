// 事件 API：on / off / emit；订阅登记在页面本地，断线重连后自动重放。

import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { PLUGIN_RESERVED_EVENTS } from "@cogx/shared/types/events";
import { createApiError } from "@src/api/error";
import { invokeHandler } from "@src/api/handler";
import { requireFunction, requireInteger } from "@src/api/validate";
import { INTERNAL_EVENT_PREFIX } from "@src/internal";
import type {
  EmitOptions,
  EventHandler,
  EventHandlerContext,
  EventsApi,
  OffOptions,
  OnOptions,
} from "@src/public-types";
import type { PluginTransport } from "@src/transport/types";

export type { EmitOptions, EventHandler, EventHandlerContext, EventsApi, OffOptions, OnOptions };

// 宿主保留事件名：插件可以订阅，但不能 emit；清单由 Rust 契约生成。
const RESERVED_EVENT_NAMES: readonly string[] = PLUGIN_RESERVED_EVENTS;

/// 事件运行时：公开 on/off/emit 之外的内部重放与推送分发入口。
export interface EventsRuntime extends EventsApi {
  replaySubscriptions(): void;
  dispatchPush(frame: PushFrame, payload?: ArrayBuffer | null): void;
}

interface SubscriptionRecord {
  id: number;
  events: string[];
  handler: EventHandler;
}

// 校验并规范化事件名列表：拒绝非字符串、空串与内部保留前缀。
function normalizeEventNames(rawEvents: unknown): string[] {
  let eventList: unknown[];
  if (typeof rawEvents === "string") {
    eventList = [rawEvents];
  } else if (Array.isArray(rawEvents)) {
    eventList = rawEvents;
  } else {
    throw createApiError("INVALID_ARGUMENT", "event must be a string or string array");
  }
  if (eventList.length === 0) {
    throw createApiError("INVALID_ARGUMENT", "event list must not be empty");
  }
  const normalizedEvents: string[] = [];
  for (const item of eventList) {
    if (typeof item !== "string" || item.length === 0) {
      throw createApiError("INVALID_ARGUMENT", "event name must be a non-empty string");
    }
    const normalized = item.toLowerCase();
    if (normalized.startsWith(INTERNAL_EVENT_PREFIX)) {
      throw createApiError("INVALID_ARGUMENT", "internal event name cannot be subscribed");
    }
    normalizedEvents.push(normalized);
  }
  return normalizedEvents;
}

// 创建事件 API；订阅 id 由页面本地递增生成，重连重放时保持不变。
export function createEventsApi(transport: PluginTransport): EventsRuntime {
  const subscriptions = new Map<number, SubscriptionRecord>();
  let nextSubscriptionId = 1;

  // 订阅单个或多个事件；规范化事件名并先登记本地记录，再通知宿主。
  async function on(options: OnOptions): Promise<{ id: number }> {
    const handler = requireFunction<EventHandler>(options?.handler, "handler must be a function");
    const normalizedEvents = normalizeEventNames(options?.event);
    const id = nextSubscriptionId;
    nextSubscriptionId += 1;
    // 先登记本地订阅，保证宿主回执到达前推送也不会丢；失败时回滚。
    subscriptions.set(id, { id, events: normalizedEvents, handler });
    let result: JsonValue;
    try {
      result = await transport.request<JsonValue>("events.on", {
        id,
        callback_id: id,
        events: normalizedEvents,
      });
    } catch (error) {
      subscriptions.delete(id);
      throw error;
    }
    let subscriptionId = id;
    if (typeof result === "object" && result !== null && !Array.isArray(result)) {
      const serverId = result["id"];
      if (typeof serverId === "number") {
        subscriptionId = serverId;
      }
    }
    if (subscriptionId !== id) {
      subscriptions.delete(id);
      subscriptions.set(subscriptionId, {
        id: subscriptionId,
        events: normalizedEvents,
        handler,
      });
    }
    return { id: subscriptionId };
  }

  // 解绑指定订阅；不存在的 id 幂等返回 ok。
  async function off(options: OffOptions): Promise<{ ok: true }> {
    const id = requireInteger(options?.id, "id must be a non-negative safe integer", 0);
    if (!subscriptions.has(id)) {
      return { ok: true };
    }
    // 先通知宿主成功后再删本地记录，失败时本地订阅保留，避免两边状态不一致。
    await transport.request("events.off", { id });
    subscriptions.delete(id);
    return { ok: true };
  }

  // 发送事件：只做参数校验与封装，序列化交给传输层 codec。
  async function emit(options: EmitOptions): Promise<{ ok: true }> {
    if (typeof options?.event !== "string" || options.event.length === 0) {
      throw createApiError("INVALID_ARGUMENT", "event name must be a non-empty string");
    }
    const normalizedEvent = options.event.toLowerCase();
    if (normalizedEvent.startsWith(INTERNAL_EVENT_PREFIX)) {
      throw createApiError("INVALID_ARGUMENT", "internal event name cannot be emitted");
    }
    if (RESERVED_EVENT_NAMES.includes(normalizedEvent)) {
      throw createApiError("INVALID_ARGUMENT", "reserved event name cannot be emitted");
    }
    const params: { [key: string]: JsonValue } = { event: options.event };
    let binaryData: ArrayBuffer | null = null;
    if ("data" in options) {
      if (options.data === undefined) {
        throw createApiError("INVALID_ARGUMENT", "data must not be undefined");
      }
      if (options.data instanceof ArrayBuffer) {
        binaryData = options.data;
        params["data_type"] = "binary";
      } else {
        params["data"] = options.data;
      }
    }
    if ("targets" in options) {
      if (options.targets === undefined) {
        throw createApiError("INVALID_ARGUMENT", "targets must not be undefined");
      }
      params["targets"] = options.targets;
    }
    if (binaryData !== null) {
      await transport.requestBinary("events.emit", params, binaryData);
    } else {
      await transport.request("events.emit", params);
    }
    return { ok: true };
  }

  // 重连成功后按本地注册表重放订阅，插件持有的订阅 id 保持不变。
  function replaySubscriptions(): void {
    for (const record of subscriptions.values()) {
      transport
        .request("events.on", {
          id: record.id,
          callback_id: record.id,
          events: record.events,
        })
        .catch((error: unknown) => {
          console.error("[cogx] failed to replay event subscription", error);
        });
    }
  }

  // 按事件名筛选本地订阅并逐个调用处理器；单个处理器异常不影响其他处理器。
  function dispatchPush(frame: PushFrame, payload?: ArrayBuffer | null): void {
    const data: JsonValue | ArrayBuffer = frame.binary
      ? (payload ?? new ArrayBuffer(0))
      : frame.data;
    for (const record of subscriptions.values()) {
      if (record.events.indexOf(frame.event) === -1) {
        continue;
      }
      const context: EventHandlerContext = {
        event: frame.event,
        sender: frame.sender,
        data,
      };
      invokeHandler(() => record.handler(context), "event handler");
    }
  }

  return { on, off, emit, replaySubscriptions, dispatchPush };
}
