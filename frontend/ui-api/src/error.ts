// 宿主前端 API 错误：保留稳定错误码与诊断文本，不带插件侧的 actionUrl。
// 错误码的解释文案由宿主前端注册翻译器提供，未收录的 code 回退后端诊断文本。

export interface HostApiError extends Error {
  code: string;
}

/// 宿主错误翻译器：由宿主前端注入，按错误码返回当前语言文案；未收录返回 null。
export type HostErrorTranslator = (code: string) => string | null;

let errorTranslator: HostErrorTranslator | null = null;

/// 注册或清除宿主错误翻译器；ui-api 本身不依赖任何界面/i18n 模块。
export function setHostErrorTranslator(translator: HostErrorTranslator | null): void {
  errorTranslator = translator;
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
    const translated = errorTranslator?.(error.code) ?? null;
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

// 优先展示底层诊断文本（网络地址、HTTP 状态或校验细节），空文本时回退 errorMessage。
export function errorDetail(error: unknown): string {
  if (error instanceof Error && error.message.trim().length > 0) {
    return error.message;
  }
  return errorMessage(error);
}
