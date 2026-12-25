// 方法覆盖校验：确保每个宿主方法都在 ui-api 的 api 实现里显式转发，无遗漏、无多余。

import { describe, expect, test } from "bun:test";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { HOST_METHODS } from "@cogx/shared/types/methods";

// 扫描 api 目录中所有非测试源码，收集 transport.request 的 wire 方法名。
function collectWrappedMethods(): string[] {
  const apiDir = join(import.meta.dir, "api");
  const methods = new Set<string>();
  for (const file of readdirSync(apiDir)) {
    if (!file.endsWith(".ts") || file.endsWith(".test.ts")) {
      continue;
    }
    const source = readFileSync(join(apiDir, file), "utf8");
    for (const match of source.matchAll(/transport\.request(?:<[^>]+>)?\(\s*"([^"]+)"/g)) {
      const method = match[1];
      if (method !== undefined) {
        methods.add(method);
      }
    }
  }
  return [...methods].sort();
}

describe("ui-api 方法覆盖", () => {
  // 覆盖：ui-api 转发的 wire 方法集合与 Rust 方法注册表完全一致。
  test("覆盖全部 HOST_METHODS", () => {
    expect(collectWrappedMethods()).toEqual([...HOST_METHODS].sort());
  });
});
