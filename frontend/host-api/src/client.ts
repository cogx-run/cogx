// 宿主前端客户端装配：读取引导数据、启动 WS 传输并暴露强类型 API。

import type { HostBootstrap } from "@cogx/shared/types/HostBootstrap";
import { readHostBootstrap } from "@cogx/host-api/bootstrap";
import { createHostApi } from "@cogx/host-api/host";
import type { HostApi } from "@cogx/host-api/host-types";
import { createHostTransport } from "@cogx/host-api/transport";
import type { HostTransport } from "@cogx/host-api/transport";

export interface HostClient {
  bootstrap: HostBootstrap;
  transport: HostTransport;
  api: HostApi;
}

// 从页面注入的引导数据创建并启动宿主客户端；数据缺失时返回 null。
export function createHostClient(): HostClient | null {
  const bootstrap = readHostBootstrap();
  if (bootstrap === null) {
    console.error("[cogx] host bootstrap missing or invalid");
    return null;
  }
  const transport = createHostTransport({
    token: bootstrap.token,
    ws_url: bootstrap.ws_url,
  });
  const api = createHostApi(transport);
  transport.start();
  return { bootstrap, transport, api };
}
