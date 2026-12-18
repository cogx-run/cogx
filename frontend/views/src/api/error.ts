// 宿主前端 API 错误：保留稳定错误码与诊断文本，不带插件侧的 actionUrl。

export interface HostApiError extends Error {
  code: string;
}

// 构造宿主前端统一错误对象。
export function createHostError(code: string, message: string): HostApiError {
  const error = new Error(message) as HostApiError;
  error.code = code;
  return error;
}

// 判断未知值是否带有字符串 code；用于把捕获异常统一成展示文案。
export function errorMessage(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}
