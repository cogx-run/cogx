// API 错误对象：对外 JS 字段跟随 3.1 文档（actionUrl），wire 字段仍保持 snake_case。

import type { WsErrorPayload } from "@shared/types/WsErrorPayload";

export interface CogxApiError extends Error {
  code: string;
  actionUrl: string | null;
}

// 构造与 3.1 契约一致的错误对象：code、message、actionUrl。
export function createApiError(
  code: string,
  message: string,
  actionUrl: string | null,
): CogxApiError {
  const error = new Error(message) as CogxApiError;
  error.code = code;
  error.actionUrl = actionUrl;
  return error;
}

// 把 wire 错误载荷转成 JS 错误对象；插件错误带 action_url，宿主错误没有该字段。
export function apiErrorFromPayload(payload: WsErrorPayload): CogxApiError {
  let actionUrl: string | null = null;
  if ("action_url" in payload && typeof payload.action_url === "string") {
    actionUrl = payload.action_url;
  }
  return createApiError(payload.code, payload.message, actionUrl);
}
