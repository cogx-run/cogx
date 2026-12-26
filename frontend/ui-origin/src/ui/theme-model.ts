// 主题兼容判断：主题声明的 ui 含 `*` 或当前 UI 标识即视为兼容。

import type { ThemeView } from "@cogx/shared/types/ThemeView";

// 判断主题是否兼容当前 UI。
export function isThemeCompatible(theme: ThemeView, uiId: string): boolean {
  return theme.ui.includes("*") || theme.ui.includes(uiId);
}
