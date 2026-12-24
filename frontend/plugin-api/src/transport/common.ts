// 传输公共包装：把共享 RPC 内核适配成 PluginTransport 的四种请求方法。
// WS 与 Tauri IPC 只保留载体差异，请求方法不重复实现。

import type { PluginMethod } from "@cogx/shared/types/methods";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { RpcOutcome } from "@cogx/shared/protocol/rpc";
import type { PluginTransport } from "@src/transport/types";

/// RPC 请求能力：共享 WS 客户端与 RPC 内核都满足这个最小接口。
export interface RpcRequester {
  request(
    method: string,
    params: JsonValue,
    payload?: ArrayBuffer,
    timeout_ms?: number,
  ): Promise<RpcOutcome>;
}

/// PluginTransport 的请求方法集合。
export type RpcRequestMethods = Pick<
  PluginTransport,
  "request" | "requestWithPayload" | "requestBinary" | "requestWithPayloadBinary"
>;

/// 创建四种请求方法：统一把参数与可选二进制载荷交给 RPC 内核。
export function createRpcRequestMethods(rpc: RpcRequester): RpcRequestMethods {
  return {
    async request<T = JsonValue>(method: PluginMethod, params: JsonValue): Promise<T> {
      const outcome = await rpc.request(method, params);
      return outcome.result as T;
    },
    async requestWithPayload<T = JsonValue>(
      method: PluginMethod,
      params: JsonValue,
      timeout_ms?: number,
    ): Promise<{ result: T; payload: ArrayBuffer | null }> {
      const outcome = await rpc.request(method, params, undefined, timeout_ms);
      return { result: outcome.result as T, payload: outcome.payload };
    },
    async requestBinary<T = JsonValue>(
      method: PluginMethod,
      params: JsonValue,
      payload: ArrayBuffer,
    ): Promise<T> {
      const outcome = await rpc.request(method, params, payload);
      return outcome.result as T;
    },
    async requestWithPayloadBinary<T = JsonValue>(
      method: PluginMethod,
      params: JsonValue,
      payload: ArrayBuffer,
      timeout_ms?: number,
    ): Promise<{ result: T; payload: ArrayBuffer | null }> {
      const outcome = await rpc.request(method, params, payload, timeout_ms);
      return { result: outcome.result as T, payload: outcome.payload };
    },
  };
}
