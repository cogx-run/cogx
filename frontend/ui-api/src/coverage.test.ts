// 覆盖与裸名扫描校验：路由树完全由生成事件名推导，业务代码不得裸写宿主事件名。

import { describe, expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { HOST_EVENT_NAMES } from "@cogx/shared/types/host_events";
import { routes } from "./routes";

// 递归收集路由树叶子上的全部 wire 方法名。
function collectRouteMethods(node: Record<string, unknown>): string[] {
  const methods: string[] = [];
  for (const value of Object.values(node)) {
    if (typeof value === "string") {
      methods.push(value);
      continue;
    }
    methods.push(...collectRouteMethods(value as Record<string, unknown>));
  }
  return methods;
}

describe("ui-api 事件覆盖", () => {
  // 覆盖：路由树展开后的 wire 事件集合与生成事件名完全一致，事件名保持 `<域>.<动作>` 两段。
  test("覆盖全部 HOST_EVENTS", () => {
    expect(collectRouteMethods(routes as unknown as Record<string, unknown>).sort()).toEqual(
      [...HOST_EVENT_NAMES].sort(),
    );
    for (const name of HOST_EVENT_NAMES) {
      const parts = name.split(".");
      expect(parts.length).toBe(2);
      expect(parts[0].length).toBeGreaterThan(0);
      expect(parts[1].length).toBeGreaterThan(0);
    }
  });
});

// 递归收集宿主 UI 源码文件：跳过测试文件，只扫运行中的页面与脚本。
function collectSourceFiles(directory: string): string[] {
  const files: string[] = [];
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) {
      files.push(...collectSourceFiles(path));
      continue;
    }
    if (entry.name.endsWith(".test.ts") || entry.name.endsWith(".spec.ts")) {
      continue;
    }
    if (entry.name.endsWith(".ts") || entry.name.endsWith(".vue")) {
      files.push(path);
    }
  }
  return files;
}

// 防回归：业务代码只能通过生成的命名空间薄封装调用宿主，禁止裸写事件名字面量。
describe("ui-api 裸事件名扫描", () => {
  // 覆盖：ui-origin 运行时代码不出现任何宿主事件名字符串（事件名只在生成映射里出现）。
  test("业务代码不裸写宿主事件名", () => {
    const names = new Set<string>(HOST_EVENT_NAMES);
    const offenders: string[] = [];
    for (const file of collectSourceFiles(join(import.meta.dir, "../../ui-origin/src"))) {
      // 去掉整行注释（含文档注释）后再扫，注释里用反引号提到事件名不算裸写。
      const source = readFileSync(file, "utf8").replace(/^\s*\/\/.*$/gm, "");
      for (const match of source.matchAll(/["'`]([a-z][a-z0-9_]*\.[a-z][a-z0-9_]*)["'`]/g)) {
        if (names.has(match[1])) {
          offenders.push(`${file}: ${match[1]}`);
        }
      }
    }
    expect(offenders).toEqual([]);
  });
});
