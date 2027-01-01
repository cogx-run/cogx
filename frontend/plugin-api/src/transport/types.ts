// 插件侧传输接口：业务 API 只依赖此接口，WS 与 Tauri IPC 各自实现。

import type { PluginMethod } from "@cogx/shared/types/methods";
import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

/// 插件 API 传输接口；方法名受 Rust 方法注册表生成的清单约束。
export interface PluginTransport {
  start(): void;
  dispose(): void;
  request<T = JsonValue>(method: PluginMethod, params: JsonValue): Promise<T>;
  requestWithPayload<T = JsonValue>(
    method: PluginMethod,
    params: JsonValue,
    timeout_ms?: number,
  ): Promise<{ result: T; payload: ArrayBuffer | null }>;
  requestBinary<T = JsonValue>(
    method: PluginMethod,
    params: JsonValue,
    payload: ArrayBuffer,
  ): Promise<T>;
  requestWithPayloadBinary<T = JsonValue>(
    method: PluginMethod,
    params: JsonValue,
    payload: ArrayBuffer,
    timeout_ms?: number,
  ): Promise<{ result: T; payload: ArrayBuffer | null }>;
  addOnOpen(callback: () => void): () => void;
  setPushHandler(handler: (frame: PushFrame, payload: ArrayBuffer | null) => void): void;
}
