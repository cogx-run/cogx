// 外部打开 API：把目标地址交给宿主判定并打开，不直接操作浏览器窗口。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createApiError } from "@src/api/error";
import type { PluginTransport } from "@src/transport/types";

/// openUrl 参数：待打开的地址。
export interface OpenUrlOptions {
  url: string;
}

/// 外部打开 API：openUrl 只接受 http/https，由宿主交给系统浏览器打开。
export interface OpenUrlApi {
  openUrl(options: OpenUrlOptions): Promise<{ ok: true }>;
}

/// 创建 openUrl API；只做参数类型校验，地址白名单与限流由宿主判定。
export function createOpenUrlApi(transport: PluginTransport): OpenUrlApi {
  async function openUrl(options: OpenUrlOptions): Promise<{ ok: true }> {
    const url = options?.url;
    if (typeof url !== "string" || url.trim().length === 0) {
      throw createApiError("INVALID_ARGUMENT", "openUrl url must be a non-empty string", null);
    }
    const params: { [key: string]: JsonValue } = { url };
    await transport.request("openUrl", params);
    return { ok: true };
  }
  return { openUrl };
}
