// API 错误对象：对外只暴露标准错误码与说明文本。
// CogxApiError 类型定义在公共类型入口，保证与 d.ts 契约一致。

import type { CogxApiError, ErrorCode } from "@src/public-types";

export type { CogxApiError };

// 构造统一错误对象：只保留 code 与 message（message 由 Error 自身携带）。
export function createApiError(code: ErrorCode, message: string): CogxApiError {
  const error = new Error(message) as CogxApiError;
  error.code = code;
  return error;
}
