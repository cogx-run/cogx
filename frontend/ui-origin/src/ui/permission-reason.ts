// 权限申请原因的展示文本：作者原文原样展示，缺失、空白或非字符串统一回落为宿主提供的缺失文案。

/// 取作者填写的申请原因；空值或纯空白视为未填写，返回调用方传入的缺失文案。
export function authorReasonText(reason: string | null | undefined, missing: string): string {
  if (typeof reason !== "string") {
    return missing;
  }
  const trimmed = reason.trim();
  if (trimmed.length === 0) {
    return missing;
  }
  return trimmed;
}
