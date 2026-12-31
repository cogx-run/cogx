// 授权申请 API：请求宿主弹出当前插件的独立授权弹窗。

import type { PluginTransport } from "@src/transport/types";

/// 授权申请 API：只请求宿主展示可编辑的独立授权弹窗，不能直接授予权限。
export interface PluginAuthApi {
  requestAuth(): Promise<{ ok: true }>;
}

// 创建授权申请 API；无入参，宿主从令牌识别插件。
export function createPluginAuthApi(transport: PluginTransport): PluginAuthApi {
  async function requestAuth(): Promise<{ ok: true }> {
    await transport.request("request_auth", {});
    return { ok: true };
  }
  return { requestAuth };
}
