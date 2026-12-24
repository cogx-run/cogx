// 插件侧 WS 传输适配器：连接与帧处理复用 shared/protocol 的共享 WS 客户端。

import type { PluginMethod } from "@cogx/shared/types/methods";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createWsClient } from "@cogx/shared/protocol/ws-client";
import { createApiError } from "@src/api/error";
import type { PluginTransport } from "@src/transport/types";

/// WS 传输配置：令牌、WS 地址与默认请求超时。
export interface WsTransportOptions {
  /// 当前插件页面令牌。
  token: string;
  /// 本地 WS 服务地址。
  ws_url: string;
  /// 默认请求超时毫秒；缺省使用共享客户端默认值。
  request_timeout_ms?: number;
}

// 创建一条插件侧 WS 传输实例；令牌只保存在闭包里。
export function createWsTransport(options: WsTransportOptions): PluginTransport {
  const client = createWsClient({
    token: options.token,
    ws_url: options.ws_url,
    request_timeout_ms: options.request_timeout_ms,
    createError: (code, message) => createApiError(code, message),
  });
  return {
    start: () => client.start(),
    dispose: () => client.dispose(),
    async request<T = JsonValue>(method: PluginMethod, params: JsonValue): Promise<T> {
      const outcome = await client.request(method, params);
      return outcome.result as T;
    },
    async requestWithPayload<T = JsonValue>(
      method: PluginMethod,
      params: JsonValue,
      timeout_ms?: number,
    ): Promise<{ result: T; payload: ArrayBuffer | null }> {
      const outcome = await client.request(method, params, undefined, timeout_ms);
      return { result: outcome.result as T, payload: outcome.payload };
    },
    async requestBinary<T = JsonValue>(
      method: PluginMethod,
      params: JsonValue,
      payload: ArrayBuffer,
    ): Promise<T> {
      const outcome = await client.request(method, params, payload);
      return outcome.result as T;
    },
    async requestWithPayloadBinary<T = JsonValue>(
      method: PluginMethod,
      params: JsonValue,
      payload: ArrayBuffer,
      timeout_ms?: number,
    ): Promise<{ result: T; payload: ArrayBuffer | null }> {
      const outcome = await client.request(method, params, payload, timeout_ms);
      return { result: outcome.result as T, payload: outcome.payload };
    },
    addOnOpen: (callback) => client.addOnOpen(callback),
    setPushHandler: (handler) => client.setPushHandler(handler),
  };
}
