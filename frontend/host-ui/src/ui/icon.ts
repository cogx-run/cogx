// 文字图标工具：取标题首字并按标题哈希映射固定底色，与插件缺图标时的降级规则一致。

const TEXT_ICON_COLORS: string[] = [
  "#0ea5e9",
  "#6366f1",
  "#10b981",
  "#f59e0b",
  "#ec4899",
  "#8b5cf6",
  "#14b8a6",
  "#ef4444",
];

/// 按标题做稳定哈希，返回固定色板中的背景色。
export function hashTextIconColor(text: string): string {
  let hash = 0;
  for (const character of text) {
    hash = (hash * 31 + (character.codePointAt(0) ?? 0)) >>> 0;
  }
  return TEXT_ICON_COLORS[hash % TEXT_ICON_COLORS.length] ?? "#64748b";
}

/// 取标题首字符作为文字图标；空白时兜底为问号。
export function textIconInitial(text: string): string {
  const trimmed = text.trim();
  if (trimmed.length === 0) {
    return "?";
  }
  return Array.from(trimmed)[0] ?? "?";
}
