// 引导数据脚本文本读取：宿主页与插件页共用同一个注入标签。

// 读取服务端注入的引导数据文本；标签缺失或类型不符返回 null。
export function readBootstrapText(elementId = "cogx-bootstrap"): string | null {
  const element = document.getElementById(elementId);
  if (element === null || !(element instanceof HTMLScriptElement)) {
    return null;
  }
  return element.textContent ?? "";
}

// 读取服务端注入的 JSON script 标签并解析为普通对象；缺失、非对象或非法 JSON 返回 null。
export function readJsonScriptObject(elementId: string): Record<string, unknown> | null {
  const text = readBootstrapText(elementId);
  if (text === null) {
    return null;
  }
  try {
    const parsed: unknown = JSON.parse(text);
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
      return null;
    }
    return parsed as Record<string, unknown>;
  } catch {
    return null;
  }
}
