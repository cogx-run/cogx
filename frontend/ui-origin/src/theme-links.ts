// 主题样式热切换：由 Rust 主动推送 theme-links 事件，前端只替换 link[name="cogx-theme"]。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

// 替换文档中的主题样式链接，保持声明顺序。
export function replaceThemeLinks(links: string[]): void {
  if (typeof document === "undefined" || document.head === null) {
    return;
  }
  const existing = document.head.querySelectorAll('link[name="cogx-theme"]');
  for (const node of existing) {
    node.remove();
  }
  for (const href of links) {
    const link = document.createElement("link");
    link.setAttribute("rel", "stylesheet");
    link.setAttribute("name", "cogx-theme");
    link.setAttribute("href", href);
    document.head.appendChild(link);
  }
}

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
