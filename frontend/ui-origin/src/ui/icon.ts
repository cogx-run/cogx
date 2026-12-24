// 文字图标工具：取标题首字，背景色按插件标识稳定哈希映射到 HSL；仅前端计算，不落盘。

/// 按插件标识做稳定 FNV-1a 哈希，映射到对比度稳定的 HSL 背景色。
export function hashPluginIconColor(pluginId: string): string {
  let hash = 0x811c9dc5;
  for (const character of pluginId) {
    hash ^= character.codePointAt(0) ?? 0;
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  const hue = hash % 360;
  const saturation = 58;
  const lightness = 46;
  return `hsl(${hue} ${saturation}% ${lightness}%)`;
}

/// 取标题首字符作为文字图标；空白时兜底为问号。
export function textIconInitial(text: string): string {
  const trimmed = text.trim();
  if (trimmed.length === 0) {
    return "?";
  }
  return Array.from(trimmed)[0] ?? "?";
}
