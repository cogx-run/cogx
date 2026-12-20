// 宿主前端 API 错误：保留稳定错误码与诊断文本，不带插件侧的 actionUrl。
// 错误码的解释文案由前端字典按 code 映射，未收录的 code 回退后端诊断文本。

import { translate, currentLanguage } from "@src/i18n";

export interface HostApiError extends Error {
  code: string;
}

// 构造宿主前端统一错误对象。
export function createHostError(code: string, message: string): HostApiError {
  const error = new Error(message) as HostApiError;
  error.code = code;
  return error;
}

// 判断是否为带字符串 code 的宿主错误。
function isHostApiError(error: unknown): error is HostApiError {
  return (
    error instanceof Error &&
    typeof (error as Partial<HostApiError>).code === "string" &&
    (error as Partial<HostApiError>).code !== ""
  );
}

// 把任意异常转换成当前语言的展示文案：已知错误码查字典，未知回退原始信息。
export function errorMessage(error: unknown): string {
  if (isHostApiError(error)) {
    const translated = translate(currentLanguage.value, `errors.${error.code}`);
    if (translated !== null) {
      return translated;
    }
    return error.message;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}
