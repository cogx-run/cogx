// 事件 API：on / off / emit；订阅登记在页面本地，断线重连后自动重放。

import type { PushFrame } from "@shared/types/PushFrame";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import { createApiError } from "@src/api/error";
import type { WsTransport } from "@src/transport/ws";

export interface EventHandlerContext {
  event: string;
  sender: string | null;
  data: JsonValue;
}

export type EventHandler = (context: EventHandlerContext) => void | Promise<void>;

export interface OnOptions {
  event: string | string[];
  handler: EventHandler;
}

export interface OffOptions {
  id: number;
}

export interface EmitOptions {
  event: string;
  data?: JsonValue;
  targets?: string[];
}

export interface EventsApi {
  on(options: OnOptions): Promise<{ id: number }>;
  off(options: OffOptions): Promise<{ ok: true }>;
  emit(options: EmitOptions): Promise<{ ok: true }>;
  replaySubscriptions(): void;
  dispatchPush(frame: PushFrame): void;
}

interface SubscriptionRecord {
  id: number;
  events: string[];
  handler: EventHandler;
}

// 创建事件 API；订阅 id 由页面本地递增生成，重连重放时保持不变。
export function createEventsApi(transport: WsTransport): EventsApi {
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
      normalizedEvents.push(item.toLowerCase());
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
    if (
      typeof options.id !== "number" ||
      !Number.isSafeInteger(options.id) ||
      options.id < 0
    ) {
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
    const params: { [key: string]: JsonValue } = { event: options.event };
    if ("data" in options) {
      if (options.data === undefined) {
        throw createApiError("INVALID_ARGUMENT", "data must not be undefined", null);
      }
      params["data"] = options.data;
    }
    if ("targets" in options) {
      if (options.targets === undefined) {
        throw createApiError("INVALID_ARGUMENT", "targets must not be undefined", null);
      }
      params["targets"] = options.targets;
    }
    await transport.request("events.emit", params);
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
  function dispatchPush(frame: PushFrame): void {
    for (const record of subscriptions.values()) {
      if (record.events.indexOf(frame.event) === -1) {
        continue;
      }
      const context: EventHandlerContext = {
        event: frame.event,
        sender: frame.sender,
        data: frame.data,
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
