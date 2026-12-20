// 共享二进制 WS 客户端：宿主前端与插件页面共用同一套连接、重连、请求匹配与推送分发逻辑。
// 错误对象由调用方工厂创建，以保留宿主错误（无 actionUrl）与插件错误（带 actionUrl）的差异。

import type { PushFrame } from "../types/PushFrame";
import type { RequestFrame } from "../types/RequestFrame";
import type { WsErrorPayload } from "../types/WsErrorPayload";
import type { JsonValue } from "../types/serde_json/JsonValue";
import { encodeRequestBytes } from "./codec";
import { decodeIncomingMessage } from "./incoming";
import { computeReconnectDelay } from "./reconnect";

// 连接等待超时（毫秒）。
const CONNECT_TIMEOUT_MS = 2000;
const DEFAULT_REQUEST_TIMEOUT_MS = 30000;

/// 错误工厂：宿主与插件按各自错误结构实现。
export type WsErrorFactory = (code: string, message: string, actionUrl?: string | null) => Error;

/// WS 客户端配置：令牌、服务地址、默认请求超时与错误工厂。
export interface WsClientOptions {
  /// 请求帧携带的页面令牌。
  token: string;
  /// 本地 WS 服务地址。
  ws_url: string;
  /// 默认请求超时毫秒；缺省为 30 秒，0 表示不超时。
  request_timeout_ms?: number;
  /// 按宿主/插件错误结构创建错误对象。
  createError: WsErrorFactory;
}

/// 请求结果：JSON 头里的 result 与可选二进制载荷。
export interface WsRequestOutcome {
  /// 响应头中的 result 字段。
  result: JsonValue;
  /// 响应附带的原始二进制载荷；无载荷时为 null。
  payload: ArrayBuffer | null;
}

/// 统一 WS 客户端接口；插件与宿主传输各自做薄适配。
export interface WsClient {
  /// 发起连接，断线后按退避重连。
  start(): void;
  /// 停止重连、关闭连接并拒绝等待中的请求。
  dispose(): void;
  /// 发送请求并等待同 id 响应；可选二进制载荷与覆盖超时。
  request(
    method: string,
    params: JsonValue,
    payload?: ArrayBuffer,
    timeout_ms?: number,
  ): Promise<WsRequestOutcome>;
  addOnOpen(callback: () => void): void;
  setPushHandler(handler: (frame: PushFrame, payload: ArrayBuffer | null) => void): void;
}

interface PendingRequest {
  resolve: (outcome: WsRequestOutcome) => void;
  reject: (reason: Error) => void;
  timer: ReturnType<typeof setTimeout> | null;
}

interface OpenWaiter {
  resolve: () => void;
  reject: (reason: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}

// 从响应错误载荷构造统一错误对象；插件错误带 action_url 时原样透传。
function responseError(error: WsErrorPayload, createError: WsErrorFactory): Error {
  const actionUrl = "action_url" in error ? error.action_url : null;
  return createError(error.code, error.message, actionUrl ?? null);
}

/// 创建共享二进制 WS 客户端。
export function createWsClient(options: WsClientOptions): WsClient {
  const token = options.token;
  const wsUrl = options.ws_url;
  const createError = options.createError;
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
  let pushHandler: ((frame: PushFrame, payload: ArrayBuffer | null) => void) | null = null;
  const pending = new Map<number, PendingRequest>();
  const openWaiters: OpenWaiter[] = [];
  const onOpenCallbacks: Array<() => void> = [];

  function isOpen(): boolean {
    return socket !== null && socket.readyState === WebSocket.OPEN;
  }

  function rejectAllPending(message: string): void {
    const error = createError("DISCONNECTED", message);
    const entries = Array.from(pending.values());
    pending.clear();
    for (const entry of entries) {
      if (entry.timer !== null) {
        clearTimeout(entry.timer);
      }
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
    const incoming = decodeIncomingMessage(raw);
    if (incoming === null) {
      console.warn("[cogx] dropped malformed binary frame from host");
      return;
    }
    if (incoming.kind === "push") {
      if (pushHandler !== null) {
        pushHandler(incoming.frame, incoming.payload);
      }
      return;
    }
    const frame = incoming.frame;
    const entry = pending.get(frame.id);
    if (entry === undefined) {
      return;
    }
    pending.delete(frame.id);
    if (entry.timer !== null) {
      clearTimeout(entry.timer);
    }
    if ("result" in frame) {
      entry.resolve({ result: frame.result, payload: incoming.payload });
      return;
    }
    entry.reject(responseError(frame.error, createError));
  }

  // 建立连接并绑定事件：open 时重置重连退避并唤醒等待者，close 时清空在途请求并安排重连。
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
          console.error("[cogx] ws onOpen callback failed", error);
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

  // 等待连接可用；超时后从等待队列移除并返回 DISCONNECTED 错误。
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
          reject(createError("DISCONNECTED", "connection to host timed out"));
        }, CONNECT_TIMEOUT_MS),
      };
      openWaiters.push(waiter);
    });
  }

  // 请求实现：分配递增 id、等待连接打开、编码帧并登记 pending，响应或超时后清理登记。
  async function request(
    method: string,
    params: JsonValue,
    payload?: ArrayBuffer,
    timeout_ms?: number,
  ): Promise<WsRequestOutcome> {
    const id = nextRequestId;
    nextRequestId += 1;
    if (!isOpen()) {
      await waitForOpen();
    }
    return new Promise<WsRequestOutcome>((resolve, reject) => {
      const current = socket;
      if (current === null || current.readyState !== WebSocket.OPEN) {
        reject(createError("DISCONNECTED", "not connected to host"));
        return;
      }
      const frame: RequestFrame = { id, token, method, params };
      let encoded: ArrayBuffer;
      try {
        encoded = encodeRequestBytes(frame, payload);
      } catch {
        reject(createError("INVALID_ARGUMENT", "request frame is not serializable"));
        return;
      }
      const effectiveTimeout = timeout_ms === undefined ? requestTimeoutMs : timeout_ms;
      const timer =
        effectiveTimeout > 0
          ? setTimeout(() => {
              const timedOut = pending.get(id);
              if (timedOut === undefined) {
                return;
              }
              pending.delete(id);
              timedOut.reject(createError("TIMEOUT", "request to host timed out"));
            }, effectiveTimeout)
          : null;
      const pendingRequest: PendingRequest = { resolve, reject, timer };
      pending.set(id, pendingRequest);
      try {
        current.send(encoded);
      } catch {
        if (pendingRequest.timer !== null) {
          clearTimeout(pendingRequest.timer);
        }
        pending.delete(id);
        reject(createError("DISCONNECTED", "failed to send request"));
      }
    });
  }

  function addOnOpen(callback: () => void): void {
    onOpenCallbacks.push(callback);
  }

  function setPushHandler(handler: (frame: PushFrame, payload: ArrayBuffer | null) => void): void {
    pushHandler = handler;
  }

  function start(): void {
    if (started) {
      return;
    }
    started = true;
    connect();
  }

  // 销毁客户端：清理重连定时器、关闭当前 socket、拒绝等待者与所有在途请求。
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
    const error = createError("DISCONNECTED", "transport disposed");
    const waiters = openWaiters.splice(0, openWaiters.length);
    for (const waiter of waiters) {
      clearTimeout(waiter.timer);
      waiter.reject(error);
    }
    rejectAllPending("transport disposed");
  }

  return { start, dispose, request, addOnOpen, setPushHandler };
}
