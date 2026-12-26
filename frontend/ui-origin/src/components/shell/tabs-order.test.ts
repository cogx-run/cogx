// 标签拖动排序单元测试：前后移动、原地拖动与无效拖动。

import { describe, expect, test } from "bun:test";
import { reorderTabIds } from "@src/components/shell/tabs-order";

describe("tabs-order", () => {
  // 覆盖：向前或向后拖动都把标签插到目标位置，原数组不被修改。
  test("moves tab to target position", () => {
    const ids = ["a", "b", "c", "d"];
    expect(reorderTabIds(ids, "a", "c")).toEqual(["b", "c", "a", "d"]);
    expect(reorderTabIds(ids, "d", "b")).toEqual(["a", "d", "b", "c"]);
    expect(ids).toEqual(["a", "b", "c", "d"]);
  });

  // 覆盖：原地拖动与未知标识返回 null。
  test("ignores no-op and unknown drags", () => {
    expect(reorderTabIds(["a", "b"], "a", "a")).toBeNull();
    expect(reorderTabIds(["a", "b"], "x", "a")).toBeNull();
    expect(reorderTabIds(["a", "b"], "a", "x")).toBeNull();
  });
});
