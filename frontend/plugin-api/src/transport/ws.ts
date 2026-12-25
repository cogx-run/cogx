// 插件侧 WS 传输适配器：连接与帧处理复用 shared/protocol 的共享 WS 客户端。

import { createWsClient } from "@cogx/shared/protocol/ws-client";
import { createApiError } from "@src/api/error";
import type { ErrorCode } from "@src/public-types";
import { createRpcRequestMethods } from "@src/transport/common";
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
    createError: (code, message) => createApiError(code as ErrorCode, message),
  });
  return {
    start: () => client.start(),
    dispose: () => client.dispose(),
    ...createRpcRequestMethods(client),
    addOnOpen: (callback) => client.addOnOpen(callback),
    setPushHandler: (handler) => client.setPushHandler(handler),
  };
}
