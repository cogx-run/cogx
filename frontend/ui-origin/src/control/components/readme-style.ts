// 说明书 Shadow DOM 共享样式：隔离 Markdown / HTML 渲染结果，不受宿主与主题样式影响。

export const README_SHADOW_STYLE = `
  :host { display: block; }
  .readme { color: var(--foreground); font-size: var(--font-size-sm); line-height: 1.7; word-break: break-word; user-select: text; -webkit-user-select: text; }
  .readme h1 { font-size: var(--font-size-lg); font-weight: 600; margin: 0 0 12px; }
  .readme h2 { font-size: var(--font-size-base); font-weight: 600; margin: 18px 0 8px; }
  .readme h3 { font-size: var(--font-size-sm); font-weight: 600; margin: 14px 0 6px; }
  .readme p { margin: 0 0 10px; }
  .readme ul, .readme ol { margin: 0 0 10px; padding-left: 20px; }
  .readme li { margin: 2px 0; }
  .readme code { background: var(--muted); border-radius: var(--radius-sm); padding: 1px 4px; font-size: var(--font-size-xs); }
  .readme pre { background: var(--muted); color: var(--foreground); padding: 12px; border-radius: var(--radius-md); overflow: auto; }
  .readme pre code { background: transparent; color: inherit; padding: 0; }
  .readme a { color: var(--primary); text-decoration: underline; }
  .readme table { border-collapse: collapse; margin: 0 0 12px; }
  .readme th, .readme td { border: 1px solid var(--border); padding: 4px 8px; }
  .readme blockquote { border-left: 3px solid var(--border); margin: 0 0 10px; padding-left: 10px; color: var(--muted-foreground); }
  .readme img { max-width: 100%; }
`;
