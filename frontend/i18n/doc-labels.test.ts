// 文案漂移校验：assets/doc 下用「」标注的界面文案必须能在中文字典里找到，
// 界面按钮改名或文档写错名字时靠测试提醒同步（例如导入按钮的旧称「压缩包」「读取剪切板」）。

import { describe, expect, test } from "bun:test";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

const ROOT = join(import.meta.dir, "..", "..");
const DOC_DIRECTORY = join(ROOT, "assets", "doc");
const LOCALE_PATH = join(import.meta.dir, "locales", "zh-cn.json");

/// 把字典里全部字符串值拼成一段文本，界面文案做包含判断即可。
function collectStrings(value: unknown, output: string[]): void {
  if (typeof value === "string") {
    output.push(value);
    return;
  }
  if (value === null || typeof value !== "object") {
    return;
  }
  for (const item of Object.values(value as Record<string, unknown>)) {
    collectStrings(item, output);
  }
}

/// 复合写法、带占位符或本就是给 AI 的提问示例，不对应单条界面文案，逐条登记并写明原因。
const ALLOWED_COMPOSITE = new Set([
  // 多项按钮合并成一句（“启动/关闭”“已隐藏（N）”等）
  "以壁纸模式启动/重启",
  "启动/关闭",
  "在访达/资源管理器中显示",
  "在访达中显示 / 在资源管理器中显示 / 在文件管理器中显示",
  "已隐藏（N）",
  "插件坞 · 工作区名",
  "来自 xxx 工作区 xxx 插件的授权申请",
  "添加到工作区/取消添加",
  // helper.md：示例提问与对用户说的话，不是界面文案
  "CogX 是什么 / 你能做什么 / 有什么特色",
  "当前运行环境",
  "是否允许我把文件直接写入上述目录",
  "隐藏的项目",
  // plugin-api.md：菜单路径写法
  "全局管理 → 壁纸模式",
  "工作区 + 插件",
]);

const docLabels = new Set<string>();
for (const name of readdirSync(DOC_DIRECTORY)) {
  if (!name.endsWith(".md")) {
    continue;
  }
  const content = readFileSync(join(DOC_DIRECTORY, name), "utf8");
  for (const match of content.matchAll(/「([^「」]+)」/g)) {
    docLabels.add(match[1]);
  }
}

const strings: string[] = [];
collectStrings(JSON.parse(readFileSync(LOCALE_PATH, "utf8")), strings);
const localeBlob = strings.join("\n");

describe("assets/doc 界面文案漂移", () => {
  // 覆盖：文档里每处「」标注若不是已知复合写法，就必须是字典里真实存在的文案。
  test("文档标注的界面文案都存在于中文字典", () => {
    const missing = [...docLabels]
      .filter((label) => !localeBlob.includes(label))
      .filter((label) => !ALLOWED_COMPOSITE.has(label))
      .sort();
    expect(missing).toEqual([]);
  });

  // 覆盖：白名单只保留仍在使用且仍不在字典里的条目，文案补齐或文档删改后及时清理。
  test("白名单没有失效或已可匹配的条目", () => {
    const stale = [...ALLOWED_COMPOSITE]
      .filter((label) => !docLabels.has(label) || localeBlob.includes(label))
      .sort();
    expect(stale).toEqual([]);
  });
});
