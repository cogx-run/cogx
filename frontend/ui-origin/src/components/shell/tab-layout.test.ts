// 标签栏布局单元测试：覆盖最大宽度、缩窄、溢出按钮与激活标签保留。

import { describe, expect, test } from "bun:test";
import { MAX_TAB_WIDTH, MIN_TAB_WIDTH, computeTabsLayout } from "@src/components/shell/tab-layout";

const tabs = [
  { id: "a", title: "A" },
  { id: "b", title: "B" },
  { id: "c", title: "C" },
];

describe("tab-layout", () => {
  // 覆盖：空间充足时标签保持最大宽度且不出现溢出按钮。
  test("keeps max width when all tabs fit", () => {
    const layout = computeTabsLayout(tabs, "a", 500);
    expect(layout.overflow).toBe(false);
    expect(layout.visibleTabs.map((tab) => tab.id)).toEqual(["a", "b", "c"]);
    expect(layout.tabWidth).toBe(MAX_TAB_WIDTH);
  });

  // 覆盖：放不下最大宽度但在最小宽度内时，所有标签一起缩窄且不出现溢出按钮。
  test("shrinks tabs only when max widths overflow", () => {
    const layout = computeTabsLayout(tabs, "a", 360);
    expect(layout.overflow).toBe(false);
    expect(layout.visibleTabs.map((tab) => tab.id)).toEqual(["a", "b", "c"]);
    expect(layout.tabWidth).toBeLessThan(MAX_TAB_WIDTH);
    expect(layout.tabWidth).toBeGreaterThanOrEqual(MIN_TAB_WIDTH);
  });

  // 覆盖：最小宽度仍放不下时出现溢出按钮，隐藏标签通过下拉框访问。
  test("shows overflow button when min widths no longer fit", () => {
    const layout = computeTabsLayout(tabs, "a", 300);
    expect(layout.overflow).toBe(true);
    expect(layout.visibleTabs.map((tab) => tab.id)).toEqual(["a", "b"]);
    expect(layout.tabWidth).toBeGreaterThanOrEqual(MIN_TAB_WIDTH);
  });

  // 覆盖：激活标签被折叠时替换末尾可见项，保证当前页可见。
  test("keeps active tab visible when it would be hidden", () => {
    const layout = computeTabsLayout(tabs, "c", 300);
    expect(layout.overflow).toBe(true);
    expect(layout.visibleTabs.map((tab) => tab.id)).toEqual(["a", "c"]);
  });

  // 覆盖：极窄宽度下仅保留溢出按钮。
  test("keeps only overflow button on very narrow width", () => {
    const layout = computeTabsLayout(tabs, "a", 120);
    expect(layout.overflow).toBe(true);
    expect(layout.visibleTabs).toEqual([]);
  });
});
