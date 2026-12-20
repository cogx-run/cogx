// 插件侧传输接口：业务 API 只依赖此接口，WS 与 Tauri IPC 各自实现。

import type { PushFrame } from "@shared/types/PushFrame";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";

/// 插件 API 传输接口；返回值为 JSON 头里的 result，二进制载荷单独返回。
export interface PluginTransport {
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
  setPushHandler(handler: (frame: PushFrame, payload: ArrayBuffer | null) => void): void;
  /// Weblet 专用：经 Tauri 命令交给 WebView 原生求值，一般插件不实现。
  nativeEval?(script: string): Promise<void>;
  dispose(): void;
}
