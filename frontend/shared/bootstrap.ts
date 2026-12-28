// 引导数据脚本文本读取：宿主页与插件页共用同一个注入标签。

// 读取服务端注入的引导数据文本；标签缺失或类型不符返回 null。
export function readBootstrapText(elementId = "cogx-bootstrap"): string | null {
  const element = document.getElementById(elementId);
  if (element === null || !(element instanceof HTMLScriptElement)) {
    return null;
  }
  return element.textContent ?? "";
}
