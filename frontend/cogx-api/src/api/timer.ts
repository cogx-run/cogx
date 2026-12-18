// 定时器 API：计时在宿主侧完成，页面只保存注册表用于断线重放与回调分发。

import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import type { PushFrame } from "@shared/types/PushFrame";
import { createApiError } from "@src/api/error";
import type { WsTransport } from "@src/transport/ws";

/// 宿主推送定时回调使用的保留事件名，与 Rust 端保持一致。
export const TIMER_PUSH_EVENT = "_cogx_timer";

/// 定时回调参数：三种定时器形状一致。
export interface TimerHandlerContext {
  now: number;
  elapsed: number;
  missed: number;
}

export type TimerHandler = (context: TimerHandlerContext) => void | Promise<void>;

export interface TimerEveryOptions {
  ms: number;
  handler: TimerHandler;
}

export interface TimerAfterOptions {
  ms: number;
  handler: TimerHandler;
}

export interface TimerAtOptions {
  time: number;
  handler: TimerHandler;
}

export interface TimerClearOptions {
  id: number;
}

interface TimerRegistration {
  id: number;
  method: "every" | "after" | "at";
  params: Record<string, JsonValue>;
  handler: TimerHandler;
}

export interface TimerApi {
  every(options: TimerEveryOptions): Promise<{ id: number }>;
  after(options: TimerAfterOptions): Promise<{ id: number }>;
  at(options: TimerAtOptions): Promise<{ id: number }>;
  clear(options: TimerClearOptions): Promise<{ ok: true }>;
  replayTimers(): void;
  dispatchPush(frame: PushFrame): boolean;
}

/// 页面可见的定时器接口（不暴露重放与内部推送方法）。
export interface PublicTimerApi {
  every(options: TimerEveryOptions): Promise<{ id: number }>;
  after(options: TimerAfterOptions): Promise<{ id: number }>;
  at(options: TimerAtOptions): Promise<{ id: number }>;
  clear(options: TimerClearOptions): Promise<{ ok: true }>;
}

// 校验延时毫秒：必须是大于 0 的安全整数。
function validateDelayMs(ms: unknown): number {
  if (typeof ms !== "number" || !Number.isSafeInteger(ms) || ms <= 0) {
    throw createApiError("INVALID_ARGUMENT", "timer ms must be a positive integer", null);
  }
  return ms;
}

// 校验绝对时刻：13 位毫秒时间戳，至少为正整数。
function validateAtTime(time: unknown): number {
  if (typeof time !== "number" || !Number.isSafeInteger(time) || time <= 0) {
    throw createApiError("INVALID_ARGUMENT", "timer time must be a positive timestamp", null);
  }
  return time;
}

// 校验回调函数必须可调用。
function validateHandler(handler: unknown): TimerHandler {
  if (typeof handler !== "function") {
    throw createApiError("INVALID_ARGUMENT", "timer handler must be a function", null);
  }
  return handler as TimerHandler;
}

// 校验 clear 的 id：非负安全整数。
function validateTimerId(id: unknown): number {
  if (typeof id !== "number" || !Number.isSafeInteger(id) || id < 0) {
    throw createApiError("INVALID_ARGUMENT", "timer id must be a non-negative integer", null);
  }
  return id;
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
export function createTimerApi(transport: WsTransport): TimerApi {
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
    const registration: TimerRegistration = { id, method, params: requestParams, handler };
    registrations.set(id, registration);
    try {
      await transport.request(`timer.${method}`, requestParams);
    } catch (error) {
      registrations.delete(id);
      throw error;
    }
    return { id };
  }

  async function every(options: TimerEveryOptions): Promise<{ id: number }> {
    const handler = validateHandler(options?.handler);
    const ms = validateDelayMs(options?.ms);
    return register("every", { ms }, handler);
  }

  async function after(options: TimerAfterOptions): Promise<{ id: number }> {
    const handler = validateHandler(options?.handler);
    const ms = validateDelayMs(options?.ms);
    return register("after", { ms }, handler);
  }

  async function at(options: TimerAtOptions): Promise<{ id: number }> {
    const handler = validateHandler(options?.handler);
    const time = validateAtTime(options?.time);
    return register("at", { time }, handler);
  }

  // 取消定时器：先请求宿主成功再删本地记录；不存在时宿主也返回 ok。
  async function clear(options: TimerClearOptions): Promise<{ ok: true }> {
    const id = validateTimerId(options?.id);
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
    try {
      const result = registration.handler({
        now: fire.now,
        elapsed: fire.elapsed,
        missed: fire.missed,
      });
      if (result && typeof (result as Promise<void>).then === "function") {
        (result as Promise<void>).catch((error: unknown) => {
          console.error("[cogx] timer handler failed", error);
        });
      }
    } catch (error) {
      console.error("[cogx] timer handler failed", error);
    }
    return true;
  }

  return { every, after, at, clear, replayTimers, dispatchPush };
}

/// 只暴露给 window.cogx.timer 的四个公开方法。
export function publicTimerApi(api: TimerApi): PublicTimerApi {
  return {
    every: api.every,
    after: api.after,
    at: api.at,
    clear: api.clear,
  };
}
