// Tauri IPC 传输实现：二进制请求帧经 invoke 发送，推送经私有 Channel 回调；
// 请求匹配与超时复用 shared/protocol/rpc，业务 API 与 WS 共用同一个 PluginTransport 接口。

import type { PluginMethod } from "@cogx/shared/types/methods";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { decodeIncomingMessage } from "@cogx/shared/protocol/incoming";
import { createRpcClient } from "@cogx/shared/protocol/rpc";
import { createApiError } from "@src/api/error";
import type { PluginTransport } from "@src/transport/types";

const DEFAULT_REQUEST_TIMEOUT_MS = 30000;

/// Tauri IPC 桥接接口：默认取 window.__TAURI_INTERNALS__，单测可注入假实现。
export interface TauriIpcBridge {
  invoke(cmd: string, payload?: unknown): Promise<unknown>;
  transformCallback(callback: (message: unknown) => void, once?: boolean): number;
  unregisterCallback(id: number): void;
}

/// IPC 传输配置：默认请求超时与可选桥接实现；Weblet 身份由 WebView 标签绑定，不需要令牌。
export interface IpcTransportOptions {
  request_timeout_ms?: number;
  bridge?: TauriIpcBridge;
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

/// 创建 Tauri IPC 传输实例；Weblet 不持有令牌，请求帧令牌字段保持为空。
export function createIpcTransport(options: IpcTransportOptions): PluginTransport {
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
  const onOpenCallbacks: Array<() => void> = [];

  const rpc = createRpcClient({
    token: "",
    createError: (code, message) => createApiError(code, message, null),
    request_timeout_ms: requestTimeoutMs,
    send: (encoded, context) => {
      void sendEncoded(encoded, context);
    },
  });

  function cleanupChannel(): void {
    const cleanup = activeChannelCleanup;
    activeChannelCleanup = null;
    if (cleanup !== null) {
      cleanup();
    }
  }

  function handleIncomingBytes(bytes: ArrayBuffer): void {
    rpc.handleIncoming(bytes);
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

  // 等待通道就绪后经 invoke 发送请求，并把返回字节交给共享 RPC 内核。
  async function sendEncoded(
    encoded: ArrayBuffer,
    context: {
      handleIncoming: (bytes: ArrayBuffer) => void;
      rejectSend: (message: string) => void;
    },
  ): Promise<void> {
    try {
      await ensureOpen();
    } catch (error) {
      context.rejectSend(errorText(error));
      return;
    }
    if (disposed) {
      context.rejectSend("transport disposed");
      return;
    }
    const bridge = activeBridge;
    if (bridge === null) {
      context.rejectSend("Tauri IPC is unavailable");
      return;
    }
    bridge.invoke("cogx_ipc", encoded).then(
      (raw) => {
        const buffer = toArrayBuffer(raw);
        if (buffer === null) {
          context.rejectSend("invalid ipc response");
          return;
        }
        const incoming = decodeIncomingMessage(buffer);
        if (incoming === null || incoming.kind !== "response") {
          context.rejectSend("malformed ipc response frame");
          return;
        }
        context.handleIncoming(buffer);
      },
      (error: unknown) => {
        context.rejectSend(errorText(error));
      },
    );
  }

  async function request<T = JsonValue>(method: PluginMethod, params: JsonValue): Promise<T> {
    const outcome = await rpc.request(method, params);
    return outcome.result as T;
  }

  async function requestWithPayload<T = JsonValue>(
    method: PluginMethod,
    params: JsonValue,
    timeout_ms?: number,
  ): Promise<{ result: T; payload: ArrayBuffer | null }> {
    const outcome = await rpc.request(method, params, undefined, timeout_ms);
    return { result: outcome.result as T, payload: outcome.payload };
  }

  async function requestBinary<T = JsonValue>(
    method: PluginMethod,
    params: JsonValue,
    payload: ArrayBuffer,
  ): Promise<T> {
    const outcome = await rpc.request(method, params, payload);
    return outcome.result as T;
  }

  async function requestWithPayloadBinary<T = JsonValue>(
    method: PluginMethod,
    params: JsonValue,
    payload: ArrayBuffer,
    timeout_ms?: number,
  ): Promise<{ result: T; payload: ArrayBuffer | null }> {
    const outcome = await rpc.request(method, params, payload, timeout_ms);
    return { result: outcome.result as T, payload: outcome.payload };
  }

  function addOnOpen(callback: () => void): void {
    onOpenCallbacks.push(callback);
  }

  function setPushHandler(handler: (frame: PushFrame, payload: ArrayBuffer | null) => void): void {
    rpc.setPushHandler(handler);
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
    rpc.rejectAll("transport disposed");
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
