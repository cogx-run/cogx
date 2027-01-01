// 快捷键事件漂移校验：Rust 静态快捷键目录与界面中英文字典的 events 分组必须逐项一致，
// 新增、改名或删除静态事件而忘记同步字典时由本测试提醒。

import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const ROOT = join(import.meta.dir, "..", "..");
const EVENTS_SOURCE = join(ROOT, "crates", "core", "src", "contract", "events.rs");
const SHORTCUT_SOURCE = join(ROOT, "crates", "core", "src", "shortcut", "catalog.rs");

// 从契约事件文件解析快捷键宿主动作常量（SHORTCUT_ACTION_* -> 事件标识）。
function readActionConstants(): Map<string, string> {
  const source = readFileSync(EVENTS_SOURCE, "utf8");
  const constants = new Map<string, string>();
  const pattern = /pub const (SHORTCUT_ACTION_[A-Z_]+): &str = "([^"]+)";/g;
  for (const match of source.matchAll(pattern)) {
    constants.set(match[1], match[2]);
  }
  return constants;
}

// 读取静态目录中的全部事件 id；动作常量解析为实际标识，字面量原样保留。
function readStaticEventIds(): string[] {
  const constants = readActionConstants();
  const source = readFileSync(SHORTCUT_SOURCE, "utf8");
  const ids: string[] = [];
  const pattern = /^\s*id: (?:([A-Z_]+)|"([a-z0-9_.]+)"),$/gm;
  for (const match of source.matchAll(pattern)) {
    const constantName = match[1];
    const literal = match[2];
    if (constantName !== undefined) {
      const resolved = constants.get(constantName);
      if (resolved === undefined) {
        throw new Error(`unknown shortcut action constant: ${constantName}`);
      }
      ids.push(resolved);
      continue;
    }
    ids.push(literal);
  }
  return ids;
}

// 字典里的键名规则：事件 id 的点号转下划线。
function dictionaryKey(eventId: string): string {
  return eventId.replaceAll(".", "_");
}

// 读取指定语言字典 shortcuts.events 的键集合。
function readDictionaryKeys(language: string): string[] {
  const path = join(import.meta.dir, "locales", `${language}.json`);
  const dictionary = JSON.parse(readFileSync(path, "utf8")) as {
    shortcuts?: { events?: Record<string, string> };
  };
  return Object.keys(dictionary.shortcuts?.events ?? {}).sort();
}

describe("快捷键事件字典漂移", () => {
  // 覆盖：静态目录的宿主/工作区事件全部在字典中有文案，且字典没有多余或过期条目。
  test("静态快捷键事件与中英文字典一致", () => {
    const staticIds = readStaticEventIds();
    expect(staticIds.length).toBeGreaterThan(0);
    const expectedKeys = staticIds.map(dictionaryKey).sort();
    expect(readDictionaryKeys("zh-cn")).toEqual(expectedKeys);
    expect(readDictionaryKeys("en")).toEqual(expectedKeys);
  });
});
