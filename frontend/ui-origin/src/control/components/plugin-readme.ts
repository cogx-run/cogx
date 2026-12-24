// 插件说明书渲染：Markdown 转 HTML 或直接使用 HTML，统一经 DOMPurify 清理后交给 Shadow DOM。

import DOMPurify from "dompurify";
import MarkdownIt from "markdown-it";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";

const markdown = new MarkdownIt({ html: false, linkify: true, breaks: false });

/// 把说明书内容转成可直接写入 Shadow DOM 的安全 HTML。
export function renderReadmeHtml(readme: PluginReadme): string {
  const raw = readme.format === "markdown" ? markdown.render(readme.content) : readme.content;
  return DOMPurify.sanitize(raw, {
    USE_PROFILES: { html: true },
    ADD_TAGS: ["style"],
    ADD_ATTR: ["target", "rel"],
  });
}
