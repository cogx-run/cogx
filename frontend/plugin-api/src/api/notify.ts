// 通知与确认 API：notify 发通知卡，confirm 弹出宿主确认浮窗并等待用户应答。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createApiError } from "@src/api/error";
import { optionalString, requireString } from "@src/api/validate";
import type { ConfirmOptions, NotifyOptions } from "@src/public-types";
import type { PluginTransport } from "@src/transport/types";

export type { ConfirmOptions, NotifyOptions };

/// 通知与确认 API：notify 发送通知卡、confirm 弹窗等待用户选择。
export interface NotifyApi {
  notify(options: NotifyOptions): Promise<{ ok: true }>;
  confirm(options: ConfirmOptions): Promise<{ confirmed: boolean }>;
}

/// 创建通知与确认 API；wire 字段保持 snake_case。
export function createNotifyApi(transport: PluginTransport): NotifyApi {
  async function notify(options: NotifyOptions): Promise<{ ok: true }> {
    const title = requireString(options?.title, "title must be a string");
    const body = requireString(options?.body, "body must be a string");
    const params: { [key: string]: JsonValue } = { title, body };
    if (options.data !== undefined) {
      params["data"] = options.data;
    }
    await transport.request("notify", params);
    return { ok: true };
  }

  async function confirm(options: ConfirmOptions): Promise<{ confirmed: boolean }> {
    const title = requireString(options?.title, "title must be a string");
    const message = requireString(options?.message, "message must be a string");
    const confirmText = optionalString(options?.confirmText, "confirmText must be a string");
    const cancelText = optionalString(options?.cancelText, "cancelText must be a string");
    const params: { [key: string]: JsonValue } = { title, message };
    if (confirmText !== undefined) {
      params["confirm_text"] = confirmText;
    }
    if (cancelText !== undefined) {
      params["cancel_text"] = cancelText;
    }
    // 确认窗可能长时间等待用户操作：使用 0 超时关闭默认 30 秒超时。
    const outcome = await transport.requestWithPayload<JsonValue>("confirm", params, 0);
    const result = outcome.result;
    if (typeof result !== "object" || result === null || Array.isArray(result)) {
      throw createApiError("INVALID_ARGUMENT", "invalid confirm response");
    }
    const confirmed = result["confirmed"];
    if (typeof confirmed !== "boolean") {
      throw createApiError("INVALID_ARGUMENT", "invalid confirm response");
    }
    return { confirmed };
  }

  return { notify, confirm };
}
