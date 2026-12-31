// 共享 RPC 客户端内核：请求 id、在途请求超时、响应/推送解码与分发。
// 传输载体（WS / Tauri IPC）只负责把编码后的请求帧送出去，并把收到的字节交回 handleIncoming。

import type { PushFrame } from "../types/PushFrame";
import type { RequestFrame } from "../types/RequestFrame";
import type { JsonValue } from "../types/serde_json/JsonValue";
import { encodeRequestBytes } from "./codec";
import { decodeIncomingMessage } from "./incoming";

// 默认请求超时（毫秒）；0 表示不超时。
export const DEFAULT_REQUEST_TIMEOUT_MS = 30000;

/// 错误工厂：宿主与插件按各自错误结构实现。
export type RpcErrorFactory = (code: string, message: string) => Error;

/// 请求结果：JSON 头里的 result 与可选二进制载荷。
export interface RpcOutcome {
  /// 响应头中的 result 字段。
  result: JsonValue;
  /// 响应附带的原始二进制载荷；无载荷时为 null。
  payload: ArrayBuffer | null;
}

/// 发送上下文：载体用它在失败时精确清理对应请求，并把响应/推送字节交回内核。
export interface RpcSendContext {
  /// 请求编号。
  id: number;
  /// 把收到的响应或推送字节交回内核。
  handleIncoming: (bytes: ArrayBuffer) => void;
  /// 发送失败时以 DISCONNECTED 拒绝该请求。
  rejectSend: (message: string) => void;
}

/// 发送函数：WS 直接发字节，IPC 通过 invoke 发送并在返回时交回响应字节。
export type RpcSender = (encoded: ArrayBuffer, context: RpcSendContext) => void;

/// RPC 客户端配置：令牌、错误工厂、默认超时与发送函数。
export interface RpcClientOptions {
  /// 请求帧携带的令牌；Weblet IPC 传空串。
  token: string;
  /// 按宿主/插件错误结构创建错误对象。
  createError: RpcErrorFactory;
  /// 默认请求超时毫秒；缺省为 30 秒，0 表示不超时。
  request_timeout_ms?: number;
  /// 载体发送实现。
  send: RpcSender;
}

/// 共享 RPC 客户端接口：请求/响应与推送分发。
export interface RpcClient {
  /// 发送请求并等待同 id 响应；可选二进制载荷与覆盖超时。
  request(
    method: string,
    params: JsonValue,
    payload?: ArrayBuffer,
    timeout_ms?: number,
  ): Promise<RpcOutcome>;
  /// 处理一条入站字节帧：推送交给处理器，响应按 id 匹配在途请求。
  handleIncoming(raw: ArrayBuffer): void;
  /// 以 DISCONNECTED 拒绝全部在途请求。
  rejectAll(message: string): void;
  /// 设置推送处理器。
  setPushHandler(handler: (frame: PushFrame, payload: ArrayBuffer | null) => void): void;
}

interface PendingRequest {
  resolve: (outcome: RpcOutcome) => void;
  reject: (reason: Error) => void;
  timer: ReturnType<typeof setTimeout> | null;
}

/// 创建共享 RPC 客户端内核。
export function createRpcClient(options: RpcClientOptions): RpcClient {
  const token = options.token;
  const createError = options.createError;
  const send = options.send;
  const requestTimeoutMs =
    typeof options.request_timeout_ms === "number" &&
    Number.isFinite(options.request_timeout_ms) &&
    options.request_timeout_ms >= 0
      ? options.request_timeout_ms
      : DEFAULT_REQUEST_TIMEOUT_MS;
  let nextRequestId = 1;
  let pushHandler: ((frame: PushFrame, payload: ArrayBuffer | null) => void) | null = null;
  const pending = new Map<number, PendingRequest>();

  function rejectPending(id: number, message: string): void {
    const entry = pending.get(id);
    if (entry === undefined) {
      return;
    }
    pending.delete(id);
    if (entry.timer !== null) {
      clearTimeout(entry.timer);
    }
    entry.reject(createError("DISCONNECTED", message));
  }

  function rejectAll(message: string): void {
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

  function handleIncoming(raw: ArrayBuffer): void {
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
    if ("data" in frame) {
      entry.resolve({ result: frame.data, payload: incoming.payload });
      return;
    }
    entry.reject(createError(frame.error.code, frame.error.message));
  }

  function request(
    method: string,
    params: JsonValue,
    payload?: ArrayBuffer,
    timeout_ms?: number,
  ): Promise<RpcOutcome> {
    const id = nextRequestId;
    nextRequestId += 1;
    const frame: RequestFrame = { id, token, event: method, data: params };
    let encoded: ArrayBuffer;
    try {
      encoded = encodeRequestBytes(frame, payload);
    } catch {
      return Promise.reject(createError("INVALID_ARGUMENT", "request frame is not serializable"));
    }
    const effectiveTimeout = timeout_ms === undefined ? requestTimeoutMs : timeout_ms;
    const outcome = new Promise<RpcOutcome>((resolve, reject) => {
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
      pending.set(id, { resolve, reject, timer });
    });
    try {
      send(encoded, {
        id,
        handleIncoming,
        rejectSend: (message) => rejectPending(id, message),
      });
    } catch {
      rejectPending(id, "failed to send request");
    }
    return outcome;
  }

  function setPushHandler(handler: (frame: PushFrame, payload: ArrayBuffer | null) => void): void {
    pushHandler = handler;
  }

  return { request, handleIncoming, rejectAll, setPushHandler };
}
