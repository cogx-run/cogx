// 插件快捷键运行时单元测试：处理器注册、宿主内部事件分发与入参校验。

import { describe, expect, test } from "bun:test";
import { createShortcutsRuntime } from "@src/api/shortcuts";
import type { PluginShortcutMeta } from "@src/public-types";

// 构造插件快捷键声明列表。
function shortcutsMeta(): PluginShortcutMeta[] {
  return [
    { id: "toggle", title: "开始 / 暂停", scope: "global", default: "Ctrl+Alt+T" },
    { id: "reset", title: "重置", scope: "plugin", default: null },
  ];
}

describe("shortcuts runtime", () => {
  // 覆盖：宿主推送 `_cogx_shortcut` 只调用对应 id 的处理器，其它事件返回 false 交给后续分发。
  test("dispatches host pushed events by id", () => {
    const runtime = createShortcutsRuntime(shortcutsMeta());
    let toggled = 0;
    const off = runtime.on("toggle", () => {
      toggled += 1;
    });
    let resetCount = 0;
    runtime.on("reset", () => {
      resetCount += 1;
    });
    expect(runtime.handlePush("_cogx_shortcut", { id: "toggle" })).toBe(true);
    expect(toggled).toBe(1);
    expect(runtime.handlePush("_cogx_shortcut", { id: "reset" })).toBe(true);
    expect(resetCount).toBe(1);
    expect(runtime.handlePush("config-change", {})).toBe(false);
    off();
    runtime.handlePush("_cogx_shortcut", { id: "toggle" });
    expect(toggled).toBe(1);
    runtime.dispose();
  });

  // 覆盖：非法 id、未声明的 id 或处理器抛 INVALID_ARGUMENT；多个处理器按注册顺序调用，取消订阅只移除自身。
  test("validates arguments and supports multiple handlers", () => {
    const runtime = createShortcutsRuntime(shortcutsMeta());
    expect(() => runtime.on("", () => {})).toThrow();
    expect(() => runtime.on("undeclared", () => {})).toThrow();
    expect(() => runtime.on("toggle", null as never)).toThrow();
    const order: string[] = [];
    const offFirst = runtime.on("toggle", () => {
      order.push("first");
    });
    runtime.on("toggle", () => {
      order.push("second");
    });
    runtime.handlePush("_cogx_shortcut", { id: "toggle" });
    expect(order).toEqual(["first", "second"]);
    offFirst();
    runtime.handlePush("_cogx_shortcut", { id: "toggle" });
    expect(order).toEqual(["first", "second", "second"]);
    runtime.dispose();
  });
});
