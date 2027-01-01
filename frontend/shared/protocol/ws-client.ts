// 共享二进制 WS 客户端：宿主前端与插件页面共用同一套连接、重连、请求匹配与推送分发逻辑。
// 请求/响应与推送内核复用 shared/protocol/rpc，本文件只负责 WS 连接生命周期与重连。

import type { PushFrame } from "../types/PushFrame";
import type { JsonValue } from "../types/serde_json/JsonValue";
import { computeReconnectDelay } from "./reconnect";
import { createRpcClient } from "./rpc";
import type { RpcOutcome } from "./rpc";

// 连接等待超时（毫秒）。
const CONNECT_TIMEOUT_MS = 2000;

/// 错误工厂：宿主与插件按各自错误结构实现。
export type WsErrorFactory = (code: string, message: string) => Error;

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
export type WsRequestOutcome = RpcOutcome;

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
  addOnOpen(callback: () => void): () => void;
  setPushHandler(handler: (frame: PushFrame, payload: ArrayBuffer | null) => void): void;
}

interface OpenWaiter {
  resolve: () => void;
  reject: (reason: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}

/// 创建共享二进制 WS 客户端。
export function createWsClient(options: WsClientOptions): WsClient {
  const wsUrl = options.ws_url;
  const createError = options.createError;
  let socket: WebSocket | null = null;
  let reconnectAttempt = 0;
  let reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  let started = false;
  const openWaiters: OpenWaiter[] = [];
  const onOpenCallbacks: Array<() => void> = [];

  const rpc = createRpcClient({
    token: options.token,
    createError,
    request_timeout_ms: options.request_timeout_ms,
    send: (encoded, context) => {
      void sendWhenOpen(encoded, context);
    },
  });

  function isOpen(): boolean {
    return socket !== null && socket.readyState === WebSocket.OPEN;
  }

  // 等待连接可用后发送；失败时按载体语义拒绝对应请求。
  async function sendWhenOpen(
    encoded: ArrayBuffer,
    context: {
      handleIncoming: (bytes: ArrayBuffer) => void;
      rejectSend: (message: string) => void;
    },
  ): Promise<void> {
    if (!isOpen()) {
      try {
        await waitForOpen();
      } catch (error) {
        context.rejectSend(error instanceof Error ? error.message : "connection to host timed out");
        return;
      }
    }
    const current = socket;
    if (current === null || current.readyState !== WebSocket.OPEN) {
      context.rejectSend("not connected to host");
      return;
    }
    try {
      current.send(encoded);
    } catch {
      context.rejectSend("failed to send request");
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
    rpc.handleIncoming(raw);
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
      for (const callback of onOpenCallbacks.slice()) {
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
      rpc.rejectAll("connection to host lost");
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

  function addOnOpen(callback: () => void): () => void {
    onOpenCallbacks.push(callback);
    return () => {
      const index = onOpenCallbacks.indexOf(callback);
      if (index !== -1) {
        onOpenCallbacks.splice(index, 1);
      }
    };
  }

  function setPushHandler(handler: (frame: PushFrame, payload: ArrayBuffer | null) => void): void {
    rpc.setPushHandler(handler);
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
    rpc.rejectAll("transport disposed");
  }

  return {
    start,
    dispose,
    request: (method, params, payload, timeout_ms) =>
      rpc.request(method, params, payload, timeout_ms),
    addOnOpen,
    setPushHandler,
  };
}
