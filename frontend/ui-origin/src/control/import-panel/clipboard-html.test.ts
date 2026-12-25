// 剪贴板 HTML 标题读取与改写单元测试。

import { describe, expect, test } from "bun:test";
import {
  composeClipboardHtml,
  readClipboardTitle,
  sanitizeClipboardFileBase,
} from "@src/control/import-panel/clipboard-html";

describe("clipboard-html", () => {
  // 覆盖：优先读取 JSONC #cogx-meta 标题，其次读取 <title>
  test("读取标题", () => {
    expect(
      readClipboardTitle("<html><head><title>页面标题</title></head><body></body></html>"),
    ).toBe("页面标题");
    expect(
      readClipboardTitle(
        '<html><head><script id="cogx-meta">{\n  // 标题\n  title: "元数据标题",\n}</script><title>页面标题</title></head></html>',
      ),
    ).toBe("元数据标题");
    expect(readClipboardTitle("<html><body>plain</body></html>")).toBe("");
  });

  // 覆盖：改写标题同时更新 #cogx-meta 与 <title>，无标题标签时插入 <head>
  test("改写标题", () => {
    const source =
      '<html><head><script id="cogx-meta">{title: "旧标题", navbar: true}</script><title>旧标题</title></head><body></body></html>';
    const composed = composeClipboardHtml(source, "新标题");
    expect(readClipboardTitle(composed)).toBe("新标题");
    expect(composed).toContain("<title>新标题</title>");
    expect(composed).toContain('"navbar":true');
    const headOnly = composeClipboardHtml("<html><head></head><body>ok</body></html>", "标题");
    expect(headOnly).toContain("<head><title>标题</title></head>");
    expect(composeClipboardHtml("<html></html>", "  ")).toBe("<html></html>");
  });

  // 覆盖：文件名基名过滤路径分隔符与控制字符
  test("清理文件名基名", () => {
    expect(sanitizeClipboardFileBase("  my/plugin\\name  ")).toBe("my-plugin-name");
    expect(sanitizeClipboardFileBase("\u0001")).toBe("");
  });
});
