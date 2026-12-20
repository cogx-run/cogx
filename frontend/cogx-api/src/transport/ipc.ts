// Tauri IPC 传输实现：二进制请求帧经 invoke 发送，推送经私有 Channel 回调；
// 业务 API 与 WS 共用同一个 PluginTransport 接口。

import type { PushFrame } from "@shared/types/PushFrame";
import type { RequestFrame } from "@shared/types/RequestFrame";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import { FRAME_KIND_REQUEST, decodeBinaryFrame, encodeBinaryFrame } from "@shared/protocol/frame";
import { decodeIncomingFrame, encodeRequestFrame } from "@shared/protocol/codec";
import { apiErrorFromPayload, createApiError } from "@src/api/error";
import type { PluginTransport } from "@src/transport/types";

const DEFAULT_REQUEST_TIMEOUT_MS = 30000;

/// Tauri IPC 桥接接口：默认取 window.__TAURI_INTERNALS__，单测可注入假实现。
export interface TauriIpcBridge {
  invoke(cmd: string, payload?: unknown): Promise<unknown>;
  transformCallback(callback: (message: unknown) => void, once?: boolean): number;
  unregisterCallback(id: number): void;
}

/// IPC 传输配置：令牌、默认请求超时与可选桥接实现。
export interface IpcTransportOptions {
  token: string;
  request_timeout_ms?: number;
  bridge?: TauriIpcBridge;
}

interface PendingRequest {
  resolve: (value: JsonValue, payload: ArrayBuffer | null) => void;
  reject: (reason: Error) => void;
  timer: ReturnType<typeof setTimeout> | null;
}

// 读取默认 Tauri 内核桥接；不存在时按连接不可用处理。
function resolveDefaultBridge(): TauriIpcBridge {
  const internals = (window as unknown as { __TAURI_INTERNALS__?: TauriIpcBridge })
    .__TAURI_INTERNALS__;
  if (
    internals === undefined ||
    typeof internals.invoke !== "function" ||
    typeof internals.transformCallback !== "function" ||
    typeof internals.unregisterCallback !== "function"
  ) {
    throw createApiError("DISCONNECTED", "Tauri IPC is unavailable", null);
  }
  return internals;
}

// 把 invoke 拒绝值归一成可读文本。
function errorText(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return "Tauri IPC request failed";
}

// 把推送通道消息统一转成 ArrayBuffer；不认识的类型返回 null。
function toArrayBuffer(value: unknown): ArrayBuffer | null {
  if (value instanceof ArrayBuffer) {
    return value;
  }
  if (value instanceof Uint8Array) {
    const copy = new Uint8Array(value.byteLength);
    copy.set(value);
    return copy.buffer;
  }
  return null;
}

/// 创建 Tauri IPC 传输实例；令牌只保存在闭包里。
export function createIpcTransport(options: IpcTransportOptions): PluginTransport {
  const token = options.token;
  const injectedBridge = options.bridge ?? null;
  const requestTimeoutMs =
    typeof options.request_timeout_ms === "number" &&
    Number.isFinite(options.request_timeout_ms) &&
    options.request_timeout_ms > 0
      ? options.request_timeout_ms
      : DEFAULT_REQUEST_TIMEOUT_MS;
  let disposed = false;
  let opened = false;
  let openPromise: Promise<void> | null = null;
  let activeBridge: TauriIpcBridge | null = null;
  let activeChannelCleanup: (() => void) | null = null;
  let nextRequestId = 1;
  let pushHandler: ((frame: PushFrame, payload: ArrayBuffer | null) => void) | null = null;
  const pending = new Map<number, PendingRequest>();
  const onOpenCallbacks: Array<() => void> = [];

  function rejectAllPending(message: string): void {
    const error = createApiError("DISCONNECTED", message, null);
    const entries = Array.from(pending.values());
    pending.clear();
    for (const entry of entries) {
      if (entry.timer !== null) {
        clearTimeout(entry.timer);
      }
      entry.reject(error);
    }
  }

  function cleanupChannel(): void {
    const cleanup = activeChannelCleanup;
    activeChannelCleanup = null;
    if (cleanup !== null) {
      cleanup();
    }
  }

  function handleIncomingBytes(bytes: ArrayBuffer): void {
    const decoded = decodeBinaryFrame(bytes);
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
        pushHandler(frame, frame.binary ? decoded.payload : null);
      }
      return;
    }
    const entry = pending.get(frame.id);
    if (entry === undefined) {
      return;
    }
    pending.delete(frame.id);
    if (entry.timer !== null) {
      clearTimeout(entry.timer);
    }
    if ("result" in frame) {
      entry.resolve(frame.result, decoded.payload);
      return;
    }
    entry.reject(apiErrorFromPayload(frame.error));
  }

  // 建立私有推送通道并通知宿主登记页面连接；并发调用共享同一个 Promise。
  function ensureOpen(): Promise<void> {
    if (opened) {
      return Promise.resolve();
    }
    if (disposed) {
      return Promise.reject(createApiError("DISCONNECTED", "transport disposed", null));
    }
    if (openPromise !== null) {
      return openPromise;
    }
    openPromise = (async () => {
      const bridge = injectedBridge ?? resolveDefaultBridge();
      activeBridge = bridge;
      let nextIndex = 0;
      const pendingMessages = new Map<number, ArrayBuffer>();
      let endIndex: number | null = null;
      let callbackId = 0;
      let unregistered = false;
      const unregister = (): void => {
        if (unregistered) {
          return;
        }
        unregistered = true;
        bridge.unregisterCallback(callbackId);
        if (activeChannelCleanup === unregister) {
          activeChannelCleanup = null;
        }
      };
      activeChannelCleanup = unregister;
      const deliver = (value: unknown): void => {
        const buffer = toArrayBuffer(value);
        if (buffer !== null) {
          handleIncomingBytes(buffer);
        }
      };
      const channelCallback = (raw: unknown): void => {
        if (typeof raw !== "object" || raw === null) {
          return;
        }
        const record = raw as { index?: unknown; message?: unknown; end?: unknown };
        const index = typeof record.index === "number" ? record.index : -1;
        if (index < 0) {
          return;
        }
        if ("end" in record) {
          if (index === nextIndex) {
            unregister();
          } else {
            endIndex = index;
          }
          return;
        }
        if (index === nextIndex) {
          deliver(record.message);
          nextIndex += 1;
          while (pendingMessages.has(nextIndex)) {
            deliver(pendingMessages.get(nextIndex));
            pendingMessages.delete(nextIndex);
            nextIndex += 1;
          }
          if (endIndex !== null && endIndex === nextIndex) {
            unregister();
          }
          return;
        }
        const buffer = toArrayBuffer(record.message);
        if (buffer !== null) {
          pendingMessages.set(index, buffer);
        }
      };
      callbackId = bridge.transformCallback(channelCallback, false);
      try {
        await bridge.invoke("cogx_ipc_open", {
          token,
          channel: `__CHANNEL__:${callbackId}`,
        });
      } catch (error) {
        unregister();
        throw createApiError("DISCONNECTED", errorText(error), null);
      }
      if (disposed) {
        unregister();
        throw createApiError("DISCONNECTED", "transport disposed", null);
      }
      opened = true;
      for (const callback of onOpenCallbacks) {
        try {
          callback();
        } catch (error) {
          console.error("[cogx] ipc onOpen callback failed", error);
        }
      }
    })();
    openPromise.catch(() => {
      openPromise = null;
      opened = false;
    });
    return openPromise;
  }

  async function sendRequest(
    method: string,
    params: JsonValue,
    binaryPayload?: ArrayBuffer,
    timeoutOverride?: number,
  ): Promise<{ result: JsonValue; payload: ArrayBuffer | null }> {
    await ensureOpen();
    if (disposed) {
      throw createApiError("DISCONNECTED", "transport disposed", null);
    }
    const bridge = activeBridge;
    if (bridge === null) {
      throw createApiError("DISCONNECTED", "Tauri IPC is unavailable", null);
    }
    const id = nextRequestId;
    nextRequestId += 1;
    const frame: RequestFrame = { id, token, method, params };
    let encoded: ArrayBuffer;
    try {
      encoded = encodeBinaryFrame(FRAME_KIND_REQUEST, encodeRequestFrame(frame), binaryPayload);
    } catch {
      throw createApiError("INVALID_ARGUMENT", "request frame is not serializable", null);
    }
    const effectiveTimeout = timeoutOverride === undefined ? requestTimeoutMs : timeoutOverride;
    return new Promise<{ result: JsonValue; payload: ArrayBuffer | null }>((resolve, reject) => {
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
      pending.set(id, {
        resolve: (value, payload) => {
          resolve({ result: value, payload });
        },
        reject,
        timer,
      });
      bridge.invoke("cogx_ipc", encoded).then(
        (raw) => {
          const entry = pending.get(id);
          if (entry === undefined) {
            return;
          }
          pending.delete(id);
          if (entry.timer !== null) {
            clearTimeout(entry.timer);
          }
          const buffer = toArrayBuffer(raw);
          if (buffer === null) {
            entry.reject(createApiError("DISCONNECTED", "invalid ipc response", null));
            return;
          }
          const decoded = decodeBinaryFrame(buffer);
          if (decoded === null) {
            entry.reject(createApiError("DISCONNECTED", "malformed ipc response frame", null));
            return;
          }
          const incoming = decodeIncomingFrame(decoded.headerText);
          if (incoming === null || "event" in incoming) {
            entry.reject(createApiError("DISCONNECTED", "malformed ipc response header", null));
            return;
          }
          if ("result" in incoming) {
            entry.resolve(incoming.result, decoded.payload);
            return;
          }
          entry.reject(apiErrorFromPayload(incoming.error));
        },
        (error: unknown) => {
          const entry = pending.get(id);
          if (entry === undefined) {
            return;
          }
          pending.delete(id);
          if (entry.timer !== null) {
            clearTimeout(entry.timer);
          }
          entry.reject(createApiError("DISCONNECTED", errorText(error), null));
        },
      );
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

  function setPushHandler(handler: (frame: PushFrame, payload: ArrayBuffer | null) => void): void {
    pushHandler = handler;
  }

  // 经宿主命令交给 WebView 原生求值；用于注入脚本跳过远程站点 CSP。
  async function nativeEval(script: string): Promise<void> {
    await ensureOpen();
    if (disposed) {
      throw createApiError("DISCONNECTED", "transport disposed", null);
    }
    const bridge = activeBridge;
    if (bridge === null) {
      throw createApiError("DISCONNECTED", "Tauri IPC is unavailable", null);
    }
    try {
      await bridge.invoke("cogx_eval_script", { token, script });
    } catch (error) {
      throw createApiError("INTERNAL", errorText(error), null);
    }
  }

  function start(): void {
    if (opened) {
      return;
    }
    ensureOpen().catch((error: unknown) => {
      console.error("[cogx] ipc open failed", error);
    });
  }

  // 停止 IPC 传输：注销推送回调并拒绝所有在途请求。
  function dispose(): void {
    disposed = true;
    cleanupChannel();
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
    nativeEval,
  };
}
