// 主题样式热切换公共方法：宿主 UI 与插件页共用，只替换 link[name="cogx-theme"]。

// 替换文档中的主题样式链接，保持声明顺序；非浏览器环境或缺少 head 时忽略。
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
