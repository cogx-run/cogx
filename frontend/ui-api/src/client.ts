// 宿主前端客户端装配：读取引导数据、启动 WS 传输并暴露强类型 API。

import { readHostBootstrap } from "./bootstrap";
import { createHostApi } from "./host";
import type { HostApi } from "./host-types";
import { createHostTransport } from "./transport";

/// 宿主客户端可选配置：请求超时可由窗口按需覆盖。
export interface HostClientOptions {
  /// 默认请求超时毫秒；缺省使用共享客户端默认值。
  request_timeout_ms?: number;
}

/// 宿主客户端对外句柄：业务只通过 api 调方法，通过 onOpen 订阅连接恢复。
export interface HostClient {
  readonly api: HostApi;
  /// 注册 WS 连接建立或重连成功后的回调。
  onOpen(handler: () => void): void;
  /// 停止重连、关闭连接并拒绝在途请求。
  dispose(): void;
}

// 从页面注入的引导数据创建并启动宿主客户端；数据缺失时返回 null。
export function createHostClient(options: HostClientOptions = {}): HostClient | null {
  const bootstrap = readHostBootstrap();
  if (bootstrap === null) {
    console.error("[cogx] host bootstrap missing or invalid");
    return null;
  }
  const transport = createHostTransport({
    token: bootstrap.token,
    ws_url: bootstrap.ws_url,
    request_timeout_ms: options.request_timeout_ms,
  });
  const api = createHostApi(transport);
  transport.start();
  return {
    api,
    onOpen(handler: () => void): void {
      transport.addOnOpen(handler);
    },
    dispose(): void {
      transport.dispose();
    },
  };
}
