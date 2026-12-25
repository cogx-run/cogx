// 定时器 API：计时在宿主侧完成，页面只保存注册表用于断线重放与回调分发。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import { PLUGIN_INTERNAL_TIMER_EVENT } from "@cogx/shared/types/events";
import { invokeHandler } from "@src/api/handler";
import { requireFunction, requireInteger } from "@src/api/validate";
import type {
  TimerAfterOptions,
  TimerApi,
  TimerAtOptions,
  TimerClearOptions,
  TimerEveryOptions,
  TimerHandler,
  TimerHandlerContext,
} from "@src/public-types";
import type { PluginTransport } from "@src/transport/types";

export type {
  TimerAfterOptions,
  TimerApi,
  TimerAtOptions,
  TimerClearOptions,
  TimerEveryOptions,
  TimerHandler,
  TimerHandlerContext,
};

/// 宿主推送定时回调使用的保留事件名，与 Rust 端保持一致。
export const TIMER_PUSH_EVENT = PLUGIN_INTERNAL_TIMER_EVENT;

interface TimerRegistration {
  id: number;
  method: "every" | "after" | "at";
  params: Record<string, JsonValue>;
  handler: TimerHandler;
}

/// 定时器运行时：公开方法之外的内部重放与推送分发入口。
export interface TimerRuntime extends TimerApi {
  replayTimers(): void;
  dispatchPush(frame: PushFrame): boolean;
}

// 解析宿主推送的定时回调载荷；形状非法返回 null 由调用方忽略。
function parseTimerFire(
  data: JsonValue,
): { id: number; now: number; elapsed: number; missed: number } | null {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return null;
  }
  const record = data as Record<string, unknown>;
  const id = record["id"];
  const now = record["now"];
  const elapsed = record["elapsed"];
  const missed = record["missed"];
  if (typeof id !== "number" || !Number.isSafeInteger(id) || id < 0) {
    return null;
  }
  if (typeof now !== "number" || !Number.isFinite(now)) {
    return null;
  }
  if (typeof elapsed !== "number" || !Number.isFinite(elapsed) || elapsed < 0) {
    return null;
  }
  if (typeof missed !== "number" || !Number.isSafeInteger(missed) || missed < 0) {
    return null;
  }
  return { id, now, elapsed, missed };
}

/// 创建定时器 API：页面本地生成递增 id，重连后按原参数重放注册。
export function createTimerApi(transport: PluginTransport): TimerRuntime {
  const registrations = new Map<number, TimerRegistration>();
  let nextTimerId = 1;

  async function register(
    method: "every" | "after" | "at",
    params: Record<string, JsonValue>,
    handler: TimerHandler,
  ): Promise<{ id: number }> {
    const id = nextTimerId;
    nextTimerId += 1;
    const requestParams: Record<string, JsonValue> = { id, ...params };
    registrations.set(id, { id, method, params: requestParams, handler });
    try {
      await transport.request(`timer.${method}`, requestParams);
    } catch (error) {
      registrations.delete(id);
      throw error;
    }
    return { id };
  }

  async function every(options: TimerEveryOptions): Promise<{ id: number }> {
    const handler = requireFunction<TimerHandler>(
      options?.handler,
      "timer handler must be a function",
    );
    const ms = requireInteger(options?.ms, "timer ms must be a positive integer", 1);
    return register("every", { ms }, handler);
  }

  async function after(options: TimerAfterOptions): Promise<{ id: number }> {
    const handler = requireFunction<TimerHandler>(
      options?.handler,
      "timer handler must be a function",
    );
    const ms = requireInteger(options?.ms, "timer ms must be a positive integer", 1);
    return register("after", { ms }, handler);
  }

  async function at(options: TimerAtOptions): Promise<{ id: number }> {
    const handler = requireFunction<TimerHandler>(
      options?.handler,
      "timer handler must be a function",
    );
    const time = requireInteger(options?.time, "timer time must be a positive timestamp", 1);
    return register("at", { time }, handler);
  }

  // 取消定时器：先请求宿主成功再删本地记录；不存在时宿主也返回 ok。
  async function clear(options: TimerClearOptions): Promise<{ ok: true }> {
    const id = requireInteger(options?.id, "timer id must be a non-negative integer", 0);
    await transport.request("timer.clear", { id });
    registrations.delete(id);
    return { ok: true };
  }

  // 重连成功后按本地注册表重放定时器，插件持有的 id 保持不变。
  function replayTimers(): void {
    for (const record of registrations.values()) {
      transport.request(`timer.${record.method}`, record.params).catch((error: unknown) => {
        console.error("[cogx] failed to replay timer registration", error);
      });
    }
  }

  // 处理宿主定时回调推送：命中保留事件返回 true；单次定时器触发后移除本地登记。
  function dispatchPush(frame: PushFrame): boolean {
    if (frame.event !== TIMER_PUSH_EVENT) {
      return false;
    }
    const fire = parseTimerFire(frame.data);
    if (fire === null) {
      return true;
    }
    const registration = registrations.get(fire.id);
    if (registration === undefined) {
      return true;
    }
    if (registration.method !== "every") {
      registrations.delete(fire.id);
    }
    invokeHandler(
      () =>
        registration.handler({
          now: fire.now,
          elapsed: fire.elapsed,
          missed: fire.missed,
        }),
      "timer handler",
    );
    return true;
  }

  return { every, after, at, clear, replayTimers, dispatchPush };
}

/// 只暴露给 window.cogx.timer 的四个公开方法。
export function publicTimerApi(api: TimerApi): TimerApi {
  return {
    every: api.every,
    after: api.after,
    at: api.at,
    clear: api.clear,
  };
}
