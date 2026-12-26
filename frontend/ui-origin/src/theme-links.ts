// 主题样式热切换：按服务端返回的链接替换文档里的 link[name="cogx-theme"]，不刷新页面。

import type { HostClient } from "@cogx/ui-api";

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

// 向宿主重新读取当前窗口页面的主题链接并替换；失败只记录，不阻塞页面。
export async function refreshThemeLinks(client: HostClient): Promise<void> {
  try {
    const result = await client.api.theme.links();
    replaceThemeLinks(result.links);
  } catch (error) {
    console.warn("[cogx] refresh theme links failed", error);
  }
}
