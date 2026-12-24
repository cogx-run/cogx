// 事件 API：on / off / emit；订阅登记在页面本地，断线重连后自动重放。

import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createApiError } from "@src/api/error";
import { INTERNAL_EVENT_PREFIX } from "@src/internal";
import type { PluginTransport } from "@src/transport/types";

// 宿主保留事件名：插件可以订阅，但不能 emit；与服务端 EventName::parse_for_emit 保持一致。
const RESERVED_EVENT_NAMES = [
  "visibility-change",
  "config-change",
  "instance-change",
  "notify-click",
];

/// 事件回调上下文：事件名、发送方与 JSON 或二进制数据。
export interface EventHandlerContext {
  event: string;
  sender: string;
  data: JsonValue | ArrayBuffer;
}

/// 事件处理器：同步或异步执行，单个处理器异常不影响其他订阅。
export type EventHandler = (context: EventHandlerContext) => void | Promise<void>;

/// 订阅入参：一个或多个事件名与处理器。
export interface OnOptions {
  event: string | string[];
  handler: EventHandler;
}

/// 解绑入参：本地订阅编号。
export interface OffOptions {
  id: number;
}

/// 发送入参：事件名、可选 JSON/二进制数据与定向目标模式。
export interface EmitOptions {
  event: string;
  data?: JsonValue | ArrayBuffer;
  targets?: string[];
}

/// 事件 API：负责订阅生命周期、重连重放与插件间事件收发。
export interface EventsApi {
  on(options: OnOptions): Promise<{ id: number }>;
  off(options: OffOptions): Promise<{ ok: true }>;
  emit(options: EmitOptions): Promise<{ ok: true }>;
  replaySubscriptions(): void;
  dispatchPush(frame: PushFrame, payload?: ArrayBuffer | null): void;
}

interface SubscriptionRecord {
  id: number;
  events: string[];
  handler: EventHandler;
}

// 创建事件 API；订阅 id 由页面本地递增生成，重连重放时保持不变。
export function createEventsApi(transport: PluginTransport): EventsApi {
  const subscriptions = new Map<number, SubscriptionRecord>();
  let nextSubscriptionId = 1;

  // 订阅单个或多个事件；规范化事件名并先登记本地记录，再通知宿主。
  async function on(options: OnOptions): Promise<{ id: number }> {
    if (typeof options.handler !== "function") {
      throw createApiError("INVALID_ARGUMENT", "handler must be a function", null);
    }
    const rawEvents: unknown = options.event;
    let eventList: string[];
    if (typeof rawEvents === "string") {
      eventList = [rawEvents];
    } else if (Array.isArray(rawEvents)) {
      eventList = rawEvents as string[];
    } else {
      throw createApiError("INVALID_ARGUMENT", "event must be a string or string array", null);
    }
    if (eventList.length === 0) {
      throw createApiError("INVALID_ARGUMENT", "event list must not be empty", null);
    }
    const normalizedEvents: string[] = [];
    for (const item of eventList) {
      if (typeof item !== "string" || item.length === 0) {
        throw createApiError("INVALID_ARGUMENT", "event name must be a non-empty string", null);
      }
      const normalized = item.toLowerCase();
      if (normalized.startsWith(INTERNAL_EVENT_PREFIX)) {
        throw createApiError("INVALID_ARGUMENT", "internal event name cannot be subscribed", null);
      }
      normalizedEvents.push(normalized);
    }
    const id = nextSubscriptionId;
    nextSubscriptionId += 1;
    // 先登记本地订阅，保证宿主回执到达前推送也不会丢；失败时回滚。
    subscriptions.set(id, {
      id,
      events: normalizedEvents,
      handler: options.handler,
    });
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
        handler: options.handler,
      });
    }
    return { id: subscriptionId };
  }

  // 解绑指定订阅；不存在的 id 幂等返回 ok。
  async function off(options: OffOptions): Promise<{ ok: true }> {
    if (typeof options.id !== "number" || !Number.isSafeInteger(options.id) || options.id < 0) {
      throw createApiError("INVALID_ARGUMENT", "id must be a non-negative safe integer", null);
    }
    if (!subscriptions.has(options.id)) {
      return { ok: true };
    }
    // 先通知宿主成功后再删本地记录，失败时本地订阅保留，避免两边状态不一致。
    await transport.request("events.off", { id: options.id });
    subscriptions.delete(options.id);
    return { ok: true };
  }

  // 发送事件：只做参数校验与封装，序列化交给传输层 codec。
  async function emit(options: EmitOptions): Promise<{ ok: true }> {
    if (typeof options.event !== "string" || options.event.length === 0) {
      throw createApiError("INVALID_ARGUMENT", "event name must be a non-empty string", null);
    }
    const normalizedEvent = options.event.toLowerCase();
    if (normalizedEvent.startsWith(INTERNAL_EVENT_PREFIX)) {
      throw createApiError("INVALID_ARGUMENT", "internal event name cannot be emitted", null);
    }
    if (RESERVED_EVENT_NAMES.includes(normalizedEvent)) {
      throw createApiError("INVALID_ARGUMENT", "reserved event name cannot be emitted", null);
    }
    const params: { [key: string]: JsonValue } = { event: options.event };
    let binaryData: ArrayBuffer | null = null;
    if ("data" in options) {
      if (options.data === undefined) {
        throw createApiError("INVALID_ARGUMENT", "data must not be undefined", null);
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
        throw createApiError("INVALID_ARGUMENT", "targets must not be undefined", null);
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
      try {
        const result = record.handler(context);
        if (result && typeof (result as Promise<void>).then === "function") {
          (result as Promise<void>).catch((error: unknown) => {
            console.error("[cogx] event handler failed", error);
          });
        }
      } catch (error) {
        console.error("[cogx] event handler failed", error);
      }
    }
  }

  return { on, off, emit, replaySubscriptions, dispatchPush };
}
