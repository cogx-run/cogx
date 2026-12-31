// 文档漂移校验：ui-api.md 必须与 Rust 契约的 HOST_EVENTS 保持同步，事件增删改时靠测试提醒补文档。

import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { HOST_EVENT_NAMES } from "@cogx/shared/types/host_events";

const DOC_PATH = join(import.meta.dir, "ui-api.md");
const doc = readFileSync(DOC_PATH, "utf8");
const knownEvents = new Set<string>(HOST_EVENT_NAMES);
const knownDomains = new Set<string>(HOST_EVENT_NAMES.map((name) => name.split(".")[0]));

describe("ui-api.md 契约漂移", () => {
  // 覆盖：Rust 事件表里的每个事件名都在文档中出现（带反引号引用）。
  test("文档覆盖全部 HOST_EVENTS 事件", () => {
    const missing = HOST_EVENT_NAMES.filter((name) => !doc.includes(`\`${name}`));
    expect(missing).toEqual([]);
  });

  // 覆盖：文档里以 `域.动作(` 形式引用的宿主事件都真实存在，避免改名后残留旧名字。
  test("文档引用的宿主事件都存在于 HOST_EVENTS", () => {
    const unknown: string[] = [];
    for (const match of doc.matchAll(/`([a-z][a-z0-9_]*\.[a-z][a-z0-9_]*)\(/g)) {
      const name = match[1];
      const domain = name.split(".")[0];
      if (knownDomains.has(domain) && !knownEvents.has(name)) {
        unknown.push(name);
      }
    }
    expect([...new Set(unknown)]).toEqual([]);
  });
});
