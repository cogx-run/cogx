// 剪贴板工具：复制文本到系统剪贴板，失败时返回 false，由调用方按页面语境提示。

// 写入文本到系统剪贴板；浏览器或权限异常统一转为 false。
export async function copyToClipboard(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}
