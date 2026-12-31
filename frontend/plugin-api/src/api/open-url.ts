// 外部打开 API：把目标地址交给宿主判定并打开，不直接操作浏览器窗口。

import type { OpenUrlOptions } from "@src/public-types";
import type { PluginTransport } from "@src/transport/types";

export type { OpenUrlOptions };

/// 外部打开 API：openUrl 只接受 http/https，由宿主交给系统浏览器打开。
export interface OpenUrlApi {
  openUrl(options: OpenUrlOptions): Promise<{ ok: true }>;
}

/// 创建 openUrl API；参数只做透传，地址白名单与限流由宿主判定。
export function createOpenUrlApi(transport: PluginTransport): OpenUrlApi {
  async function openUrl(options: OpenUrlOptions): Promise<{ ok: true }> {
    await transport.request("open_url", { url: options?.url as string });
    return { ok: true };
  }
  return { openUrl };
}
