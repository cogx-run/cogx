// 方法覆盖校验：确保声明式路由表与 Rust `HOST_METHODS` 完全一致，无遗漏、无多余。

import { describe, expect, test } from "bun:test";
import { HOST_METHODS } from "@cogx/shared/types/methods";
import { routes } from "./routes";
import type { RouteTree } from "./routes";

// 递归收集路由树叶子上的全部 wire 方法名。
function collectRouteMethods(node: RouteTree): string[] {
  const methods: string[] = [];
  for (const value of Object.values(node)) {
    if (typeof value === "string") {
      methods.push(value);
      continue;
    }
    methods.push(...collectRouteMethods(value as RouteTree));
  }
  return methods;
}

describe("ui-api 方法覆盖", () => {
  // 覆盖：路由表展开后的 wire 方法集合与 Rust 方法注册表完全一致。
  test("覆盖全部 HOST_METHODS", () => {
    expect(collectRouteMethods(routes).sort()).toEqual([...HOST_METHODS].sort());
  });
});
