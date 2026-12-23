// 通知与确认 API：notify 发通知卡，confirm 弹出宿主确认浮窗并等待用户应答。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { createApiError } from "@src/api/error";
import type { PluginTransport } from "@src/transport/types";

/// 通知参数：标题、正文与可选原样保存的数据。
export interface NotifyOptions {
  title: string;
  body: string;
  data?: JsonValue;
}

/// 确认参数：标题、正文与两个按钮文案。
export interface ConfirmOptions {
  title: string;
  message: string;
  confirmText?: string;
  cancelText?: string;
}

/// 通知与确认 API：notify 发送通知卡、confirm 弹窗等待用户选择。
export interface NotifyApi {
  notify(options: NotifyOptions): Promise<{ ok: true }>;
  confirm(options: ConfirmOptions): Promise<{ confirmed: boolean }>;
}

// 校验必填字符串字段；类型不符直接抛 INVALID_ARGUMENT。
function requireString(value: unknown, field: string): string {
  if (typeof value !== "string") {
    throw createApiError("INVALID_ARGUMENT", `${field} must be a string`, null);
  }
  return value;
}

// 校验可选字符串字段：未提供返回 undefined，提供但类型不符抛错。
function optionalString(value: unknown, field: string): string | undefined {
  if (value === undefined) {
    return undefined;
  }
  if (typeof value !== "string") {
    throw createApiError("INVALID_ARGUMENT", `${field} must be a string`, null);
  }
  return value;
}

/// 创建通知与确认 API；wire 字段保持 snake_case。
export function createNotifyApi(transport: PluginTransport): NotifyApi {
  async function notify(options: NotifyOptions): Promise<{ ok: true }> {
    const title = requireString(options?.title, "title");
    const body = requireString(options?.body, "body");
    const params: { [key: string]: JsonValue } = { title, body };
    if (options.data !== undefined) {
      params["data"] = options.data;
    }
    await transport.request("notify", params);
    return { ok: true };
  }

  async function confirm(options: ConfirmOptions): Promise<{ confirmed: boolean }> {
    const title = requireString(options?.title, "title");
    const message = requireString(options?.message, "message");
    const confirmText = optionalString(options?.confirmText, "confirmText");
    const cancelText = optionalString(options?.cancelText, "cancelText");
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
      throw createApiError("INVALID_ARGUMENT", "invalid confirm response", null);
    }
    const confirmed = result["confirmed"];
    if (typeof confirmed !== "boolean") {
      throw createApiError("INVALID_ARGUMENT", "invalid confirm response", null);
    }
    return { confirmed };
  }

  return { notify, confirm };
}
