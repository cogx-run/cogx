// WS 通信层：负责连接、重连、请求排队与推送分发；序列化交给 codec 层。

import type { PushFrame } from "@shared/types/PushFrame";
import type { RequestFrame } from "@shared/types/RequestFrame";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import { apiErrorFromPayload } from "@src/api/error";
import type { CogxApiError } from "@src/api/error";
import { createApiError } from "@src/api/error";
import {
  FRAME_KIND_REQUEST,
  decodeBinaryFrame,
  encodeBinaryFrame,
} from "@src/transport/binary-frame";
import { decodeIncomingFrame, encodeRequestFrame } from "@src/transport/codec";

// 连接/请求超时与重连退避参数（毫秒）。
const CONNECT_TIMEOUT_MS = 2000;
const DEFAULT_REQUEST_TIMEOUT_MS = 30000;
const RECONNECT_BASE_MS = 200;
const RECONNECT_MAX_MS = 5000;

export interface WsTransportOptions {
  token: string;
  ws_url: string;
  request_timeout_ms?: number;
}

export interface WsTransport {
  start(): void;
  dispose(): void;
  request<T = JsonValue>(method: string, params: JsonValue): Promise<T>;
  requestWithPayload<T = JsonValue>(
    method: string,
    params: JsonValue,
    timeout_ms?: number,
  ): Promise<{ result: T; payload: ArrayBuffer | null }>;
  requestBinary<T = JsonValue>(method: string, params: JsonValue, payload: ArrayBuffer): Promise<T>;
  requestWithPayloadBinary<T = JsonValue>(
    method: string,
    params: JsonValue,
    payload: ArrayBuffer,
    timeout_ms?: number,
  ): Promise<{ result: T; payload: ArrayBuffer | null }>;
  addOnOpen(callback: () => void): void;
  setPushHandler(handler: (frame: PushFrame) => void): void;
}

interface PendingRequest {
  resolve: (value: JsonValue, payload: ArrayBuffer | null) => void;
  reject: (reason: CogxApiError) => void;
  timer: ReturnType<typeof setTimeout> | null;
}

// 清理请求定时器；0 超时表示不限时，定时器为空。
function clearPendingTimer(timer: ReturnType<typeof setTimeout> | null): void {
  if (timer !== null) {
    clearTimeout(timer);
  }
}

interface OpenWaiter {
  resolve: () => void;
  reject: (reason: CogxApiError) => void;
  timer: ReturnType<typeof setTimeout>;
}

// 计算断线重连延迟：200ms 起步逐次翻倍，封顶 5 秒，叠加 ±20% 抖动。
export function computeReconnectDelay(
  attempt: number,
  randomValue: number = Math.random(),
): number {
  const safeAttempt = attempt > 0 ? attempt : 0;
  const base = Math.min(RECONNECT_BASE_MS * Math.pow(2, safeAttempt), RECONNECT_MAX_MS);
  const finiteRandom = Number.isFinite(randomValue) ? randomValue : 0.5;
  const clampedRandom = Math.min(Math.max(finiteRandom, 0), 1);
  const jitter = 0.8 + clampedRandom * 0.4;
  const delay = Math.round(base * jitter);
  return Math.min(delay, RECONNECT_MAX_MS);
}

// 创建一条 WS 传输实例；令牌只保存在闭包里，不暴露给页面。
export function createWsTransport(options: WsTransportOptions): WsTransport {
  const token = options.token;
  const wsUrl = options.ws_url;
  const requestTimeoutMs =
    typeof options.request_timeout_ms === "number" &&
    Number.isFinite(options.request_timeout_ms) &&
    options.request_timeout_ms > 0
      ? options.request_timeout_ms
      : DEFAULT_REQUEST_TIMEOUT_MS;
  let socket: WebSocket | null = null;
  let reconnectAttempt = 0;
  let reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  let started = false;
  let nextRequestId = 1;
  let pushHandler: ((frame: PushFrame) => void) | null = null;
  const pending = new Map<number, PendingRequest>();
  const openWaiters: OpenWaiter[] = [];
  const onOpenCallbacks: Array<() => void> = [];

  function isOpen(): boolean {
    return socket !== null && socket.readyState === WebSocket.OPEN;
  }

  function rejectAllPending(message: string): void {
    const error = createApiError("DISCONNECTED", message, null);
    const entries = Array.from(pending.values());
    pending.clear();
    for (const entry of entries) {
      clearPendingTimer(entry.timer);
      entry.reject(error);
    }
  }

  function flushOpenWaiters(): void {
    const waiters = openWaiters.splice(0, openWaiters.length);
    for (const waiter of waiters) {
      clearTimeout(waiter.timer);
      waiter.resolve();
    }
  }

  function scheduleReconnect(): void {
    if (!started || reconnectTimer !== null) {
      return;
    }
    const delay = computeReconnectDelay(reconnectAttempt);
    reconnectAttempt += 1;
    reconnectTimer = setTimeout(() => {
      reconnectTimer = null;
      connect();
    }, delay);
  }

  function handleMessage(raw: unknown): void {
    if (!(raw instanceof ArrayBuffer)) {
      console.warn("[cogx] dropped non-binary frame from host");
      return;
    }
    const decoded = decodeBinaryFrame(raw);
    if (decoded === null) {
      console.warn("[cogx] dropped malformed binary frame from host");
      return;
    }
    const frame = decodeIncomingFrame(decoded.headerText);
    if (frame === null) {
      console.warn("[cogx] dropped malformed frame header from host");
      return;
    }
    if ("event" in frame) {
      if (pushHandler !== null) {
        pushHandler(frame);
      }
      return;
    }
    const entry = pending.get(frame.id);
    if (entry === undefined) {
      return;
    }
    pending.delete(frame.id);
    clearPendingTimer(entry.timer);
    if ("result" in frame) {
      entry.resolve(frame.result, decoded.payload);
      return;
    }
    entry.reject(apiErrorFromPayload(frame.error));
  }

  function connect(): void {
    if (!started) {
      return;
    }
    let nextSocket: WebSocket;
    try {
      nextSocket = new WebSocket(wsUrl);
    } catch (error) {
      console.error("[cogx] failed to create websocket", error);
      scheduleReconnect();
      return;
    }
    socket = nextSocket;
    nextSocket.binaryType = "arraybuffer";
    nextSocket.addEventListener("open", () => {
      if (socket !== nextSocket) {
        return;
      }
      reconnectAttempt = 0;
      flushOpenWaiters();
      for (const callback of onOpenCallbacks) {
        try {
          callback();
        } catch (error) {
          console.error("[cogx] onOpen callback failed", error);
        }
      }
    });
    nextSocket.addEventListener("message", (event) => {
      if (socket !== nextSocket) {
        return;
      }
      handleMessage(event.data);
    });
    nextSocket.addEventListener("close", () => {
      if (socket !== nextSocket) {
        return;
      }
      socket = null;
      rejectAllPending("connection to host lost");
      scheduleReconnect();
    });
    nextSocket.addEventListener("error", () => {
      // close 事件会统一收尾并触发重连。
    });
  }

  function waitForOpen(): Promise<void> {
    if (isOpen()) {
      return Promise.resolve();
    }
    return new Promise<void>((resolve, reject) => {
      const waiter: OpenWaiter = {
        resolve,
        reject,
        timer: setTimeout(() => {
          const index = openWaiters.indexOf(waiter);
          if (index !== -1) {
            openWaiters.splice(index, 1);
          }
          reject(createApiError("DISCONNECTED", "connection to host timed out", null));
        }, CONNECT_TIMEOUT_MS),
      };
      openWaiters.push(waiter);
    });
  }

  async function sendRequest(
    method: string,
    params: JsonValue,
    binaryPayload?: ArrayBuffer,
    timeoutOverride?: number,
  ): Promise<{ result: JsonValue; payload: ArrayBuffer | null }> {
    const id = nextRequestId;
    nextRequestId += 1;
    if (!isOpen()) {
      await waitForOpen();
    }
    return new Promise<{ result: JsonValue; payload: ArrayBuffer | null }>((resolve, reject) => {
      const current = socket;
      if (current === null || current.readyState !== WebSocket.OPEN) {
        reject(createApiError("DISCONNECTED", "not connected to host", null));
        return;
      }
      const frame: RequestFrame = { id, token, method, params };
      let encoded: ArrayBuffer;
      try {
        encoded = encodeBinaryFrame(FRAME_KIND_REQUEST, encodeRequestFrame(frame), binaryPayload);
      } catch {
        reject(createApiError("INVALID_ARGUMENT", "request frame is not serializable", null));
        return;
      }
      const effectiveTimeout = timeoutOverride === undefined ? requestTimeoutMs : timeoutOverride;
      const timer =
        effectiveTimeout > 0
          ? setTimeout(() => {
              const timedOut = pending.get(id);
              if (timedOut === undefined) {
                return;
              }
              pending.delete(id);
              timedOut.reject(createApiError("TIMEOUT", "request to host timed out", null));
            }, effectiveTimeout)
          : null;
      const pendingRequest: PendingRequest = {
        resolve: (value: JsonValue, payload: ArrayBuffer | null) => {
          resolve({ result: value, payload });
        },
        reject: (reason: CogxApiError) => {
          reject(reason);
        },
        timer,
      };
      pending.set(id, pendingRequest);
      try {
        current.send(encoded);
      } catch {
        clearPendingTimer(pendingRequest.timer);
        pending.delete(id);
        reject(createApiError("DISCONNECTED", "failed to send request", null));
      }
    });
  }

  async function request<T = JsonValue>(method: string, params: JsonValue): Promise<T> {
    const outcome = await sendRequest(method, params);
    return outcome.result as T;
  }

  async function requestWithPayload<T = JsonValue>(
    method: string,
    params: JsonValue,
    timeout_ms?: number,
  ): Promise<{ result: T; payload: ArrayBuffer | null }> {
    const outcome = await sendRequest(method, params, undefined, timeout_ms);
    return { result: outcome.result as T, payload: outcome.payload };
  }

  async function requestBinary<T = JsonValue>(
    method: string,
    params: JsonValue,
    payload: ArrayBuffer,
  ): Promise<T> {
    const outcome = await sendRequest(method, params, payload);
    return outcome.result as T;
  }

  async function requestWithPayloadBinary<T = JsonValue>(
    method: string,
    params: JsonValue,
    payload: ArrayBuffer,
    timeout_ms?: number,
  ): Promise<{ result: T; payload: ArrayBuffer | null }> {
    const outcome = await sendRequest(method, params, payload, timeout_ms);
    return { result: outcome.result as T, payload: outcome.payload };
  }

  function addOnOpen(callback: () => void): void {
    onOpenCallbacks.push(callback);
  }

  function setPushHandler(handler: (frame: PushFrame) => void): void {
    pushHandler = handler;
  }

  function start(): void {
    if (started) {
      return;
    }
    started = true;
    connect();
  }

  // 停止连接并清理定时器；供页面销毁与测试收尾使用。
  function dispose(): void {
    started = false;
    if (reconnectTimer !== null) {
      clearTimeout(reconnectTimer);
      reconnectTimer = null;
    }
    const current = socket;
    socket = null;
    if (current !== null) {
      try {
        current.close();
      } catch {
        // 已关闭或不可关闭时忽略异常。
      }
    }
    const error = createApiError("DISCONNECTED", "transport disposed", null);
    const waiters = openWaiters.splice(0, openWaiters.length);
    for (const waiter of waiters) {
      clearTimeout(waiter.timer);
      waiter.reject(error);
    }
    rejectAllPending("transport disposed");
  }

  return {
    start,
    dispose,
    request,
    requestWithPayload,
    requestBinary,
    requestWithPayloadBinary,
    addOnOpen,
    setPushHandler,
  };
}
