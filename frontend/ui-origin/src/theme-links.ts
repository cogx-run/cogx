// 主题样式热切换：由 Rust 主动推送 theme-links 事件，前端只替换 link[name="cogx-theme"]。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { replaceThemeLinks } from "@cogx/shared/protocol/theme-links";

export { replaceThemeLinks };

// 处理 Rust 推送的 theme-links 负载：校验 links 数组后替换主题样式链接。
export function applyThemeLinksEvent(data: JsonValue): void {
  if (data === null || typeof data !== "object" || Array.isArray(data)) {
    return;
  }
  const raw = (data as Record<string, unknown>)["links"];
  if (!Array.isArray(raw)) {
    return;
  }
  const links: string[] = [];
  for (const item of raw) {
    if (typeof item === "string") {
      links.push(item);
    }
  }
  replaceThemeLinks(links);
}
