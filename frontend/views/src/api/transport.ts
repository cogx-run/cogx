// 宿主前端 WS 传输层：只做连接、重连、请求/响应匹配与推送分发。

import type { PushFrame } from "@shared/types/PushFrame";
import type { RequestFrame } from "@shared/types/RequestFrame";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import { createHostError } from "@src/api/error";
import { FRAME_KIND_REQUEST, decodeHostFrame, encodeHostFrame } from "@src/api/binary-frame";
import { decodeHostIncoming, encodeHostRequest } from "@src/api/codec";

const CONNECT_TIMEOUT_MS = 2000;
const DEFAULT_REQUEST_TIMEOUT_MS = 30000;
const RECONNECT_BASE_MS = 200;
const RECONNECT_MAX_MS = 5000;

export interface HostTransportOptions {
  token: string;
  ws_url: string;
  request_timeout_ms?: number;
}

export interface HostTransport {
  start(): void;
  dispose(): void;
  request<T = JsonValue>(method: string, params: JsonValue): Promise<T>;
  addOnOpen(callback: () => void): void;
  setPushHandler(handler: (frame: PushFrame) => void): void;
}

interface PendingRequest {
  resolve: (value: JsonValue) => void;
  reject: (reason: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}

interface OpenWaiter {
  resolve: () => void;
  reject: (reason: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}

// 计算断线重连延迟：200ms 起步翻倍、封顶 5 秒，叠加 ±20% 抖动。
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

// 创建一条宿主 WS 传输实例；令牌只保存在闭包里。
export function createHostTransport(options: HostTransportOptions): HostTransport {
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
    const error = createHostError("DISCONNECTED", message);
    const entries = Array.from(pending.values());
    pending.clear();
    for (const entry of entries) {
      clearTimeout(entry.timer);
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
      console.warn("[cogx] host dropped non-binary frame");
      return;
    }
    const decoded = decodeHostFrame(raw);
    if (decoded === null) {
      console.warn("[cogx] host dropped malformed binary frame");
      return;
    }
    const frame = decodeHostIncoming(decoded.headerText);
    if (frame === null) {
      console.warn("[cogx] host dropped malformed frame header");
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
    clearTimeout(entry.timer);
    if ("result" in frame) {
      entry.resolve(frame.result);
      return;
    }
    entry.reject(createHostError(frame.error.code, frame.error.message));
  }

  function connect(): void {
    if (!started) {
      return;
    }
    let nextSocket: WebSocket;
    try {
      nextSocket = new WebSocket(wsUrl);
    } catch (error) {
      console.warn("[cogx] host failed to create websocket", error);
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
          console.error("[cogx] host onOpen callback failed", error);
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
      // close 事件统一收尾并触发重连。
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
          reject(createHostError("DISCONNECTED", "connection to host timed out"));
        }, CONNECT_TIMEOUT_MS),
      };
      openWaiters.push(waiter);
    });
  }

  async function request<T = JsonValue>(method: string, params: JsonValue): Promise<T> {
    const id = nextRequestId;
    nextRequestId += 1;
    if (!isOpen()) {
      await waitForOpen();
    }
    return new Promise<T>((resolve, reject) => {
      const current = socket;
      if (current === null || current.readyState !== WebSocket.OPEN) {
        reject(createHostError("DISCONNECTED", "not connected to host"));
        return;
      }
      const frame: RequestFrame = { id, token, method, params };
      let encoded: ArrayBuffer;
      try {
        encoded = encodeHostFrame(FRAME_KIND_REQUEST, encodeHostRequest(frame));
      } catch {
        reject(createHostError("INVALID_ARGUMENT", "request frame is not serializable"));
        return;
      }
      const pendingRequest: PendingRequest = {
        resolve: (value: JsonValue) => {
          resolve(value as T);
        },
        reject,
        timer: setTimeout(() => {
          const timedOut = pending.get(id);
          if (timedOut === undefined) {
            return;
          }
          pending.delete(id);
          timedOut.reject(createHostError("TIMEOUT", "request to host timed out"));
        }, requestTimeoutMs),
      };
      pending.set(id, pendingRequest);
      try {
        current.send(encoded);
      } catch {
        clearTimeout(pendingRequest.timer);
        pending.delete(id);
        reject(createHostError("DISCONNECTED", "failed to send request"));
      }
    });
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

  // 停止连接并清理定时器与等待请求。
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
    const error = createHostError("DISCONNECTED", "transport disposed");
    const waiters = openWaiters.splice(0, openWaiters.length);
    for (const waiter of waiters) {
      clearTimeout(waiter.timer);
      waiter.reject(error);
    }
    rejectAllPending("transport disposed");
  }

  return { start, dispose, request, addOnOpen, setPushHandler };
}
