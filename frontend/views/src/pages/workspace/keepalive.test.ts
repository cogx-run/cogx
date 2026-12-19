// Dock 标签保活策略单元测试：覆盖上限 8、最久未用淘汰、当前激活页保护与手动移除。

import { describe, expect, test } from "bun:test";
import { DOCK_KEEPALIVE_LIMIT, DockKeepalive } from "@src/pages/workspace/keepalive";

// 保活用 LRU 策略。
describe("DockKeepalive", () => {
  // 覆盖：达到上限前不淘汰，超过默认 8 个时返回最久未用页面
  test("超过默认上限才淘汰最久未用页面", () => {
    expect(DOCK_KEEPALIVE_LIMIT).toBe(8);
    const keepalive = new DockKeepalive();
    for (let index = 0; index < DOCK_KEEPALIVE_LIMIT; index += 1) {
      keepalive.touch(`local.p${index}`);
    }
    expect(keepalive.size()).toBe(8);
    expect(keepalive.pickEviction("local.p7")).toBeNull();

    keepalive.touch("local.p8");
    expect(keepalive.size()).toBe(9);
    expect(keepalive.pickEviction("local.p8")).toBe("local.p0");
    keepalive.remove("local.p0");
    expect(keepalive.size()).toBe(8);
    expect(keepalive.pickEviction("local.p8")).toBeNull();
  });

  // 覆盖：当前激活页即使最旧也受保护，改为淘汰次旧的页面
  test("当前激活页不参与回收", () => {
    const keepalive = new DockKeepalive();
    keepalive.touch("local.a");
    keepalive.touch("local.b");
    for (let index = 0; index < DOCK_KEEPALIVE_LIMIT; index += 1) {
      keepalive.touch(`local.extra${index}`);
    }
    expect(keepalive.pickEviction("local.a")).toBe("local.b");
    expect(keepalive.pickEviction("local.extra7")).toBe("local.a");
  });

  // 覆盖：重复访问刷新最近使用顺序，移除后不再出现在候选里
  test("重复访问刷新顺序与移除记录", () => {
    const keepalive = new DockKeepalive();
    keepalive.touch("local.a");
    keepalive.touch("local.b");
    for (let index = 0; index < 7; index += 1) {
      keepalive.touch(`local.c${index}`);
    }
    expect(keepalive.pickEviction("local.c6")).toBe("local.a");
    keepalive.touch("local.a");
    expect(keepalive.pickEviction("local.c6")).toBe("local.b");
    keepalive.remove("local.b");
    expect(keepalive.ids()).not.toContain("local.b");
    expect(keepalive.size()).toBe(8);
  });
});
