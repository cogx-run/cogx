// API 错误对象：对外只暴露 code 与 message，与宿主/插件统一的 wire 错误载荷一致。

import type { HostError } from "@cogx/shared/types/HostError";

export interface CogxApiError extends Error {
  code: string;
}

// 构造统一错误对象：只保留 code 与 message（message 由 Error 自身携带）。
export function createApiError(code: string, message: string, _legacy?: unknown): CogxApiError {
  const error = new Error(message) as CogxApiError;
  error.code = code;
  return error;
}

// 把 wire 错误载荷转成 JS 错误对象。
export function apiErrorFromPayload(payload: HostError): CogxApiError {
  return createApiError(payload.code, payload.message);
}
