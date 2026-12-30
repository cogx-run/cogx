// 插件坞数据模型单元测试：可见项过滤、独立排序与重排回写。

import { describe, expect, test } from "bun:test";
import { makePlugin, makePreset } from "@src/test-support/fixtures";
import {
  buildAllDockEntries,
  buildDockEntries,
  buildDockItemsAfterReorder,
  dockEntryTags,
  moveDockEntry,
} from "@src/ui/dock-model";

describe("dock-model", () => {
  // 覆盖：仅添加到工作区且启用的已安装插件可见（无论形态）；预设全部可见；dock.items 优先，其余按清单追加。
  test("buildDockEntries orders by items and appends remaining", () => {
    const plugins = [
      makePlugin("local.dock", { title: "Dock" }),
      makePlugin("local.solo", {
        title: "Solo",
        default_mode: "solo",
        running: true,
        running_mode: "solo",
      }),
      makePlugin("local.off", { title: "Off", enabled: false }),
      makePlugin("local.missing", { title: "Missing", installed: false }),
      makePlugin("local.unfav", { title: "Unfav", added: false }),
    ];
    const presets = [makePreset("p-00", { name: "办公" }), makePreset("p-01", { name: "三分" })];
    const entries = buildDockEntries(plugins, presets, [
      { kind: "preset", id: "p-01" },
      { kind: "plugin", id: "local.dock" },
    ]);
    expect(entries.map((entry) => entry.key)).toEqual([
      "preset:p-01",
      "plugin:local.dock",
      "plugin:local.solo",
      "preset:p-00",
    ]);
  });

  // 覆盖：重排后写回完整排序，未在当前可见集合里的旧项保留在末尾。
  test("buildDockItemsAfterReorder keeps hidden items tail", () => {
    const plugins = [makePlugin("local.a", { title: "A" }), makePlugin("local.b", { title: "B" })];
    const presets = [makePreset("p-00", { name: "P" })];
    const entries = buildDockEntries(plugins, presets, []);
    const reordered = [entries[2], entries[0], entries[1]];
    const items = buildDockItemsAfterReorder(reordered ?? [], [
      { kind: "plugin", id: "local.hidden" },
    ]);
    expect(items).toEqual([
      { kind: "preset", id: "p-00" },
      { kind: "plugin", id: "local.a" },
      { kind: "plugin", id: "local.b" },
      { kind: "plugin", id: "local.hidden" },
    ]);
  });

  // 覆盖：上下移动不越界，未知键保持原顺序。
  test("moveDockEntry moves within bounds", () => {
    const plugins = [makePlugin("local.a", { title: "A" }), makePlugin("local.b", { title: "B" })];
    const entries = buildDockEntries(plugins, [], []);
    expect(moveDockEntry(entries, "plugin:local.b", -1).map((entry) => entry.key)).toEqual([
      "plugin:local.b",
      "plugin:local.a",
    ]);
    expect(moveDockEntry(entries, "plugin:local.a", -1)).toEqual(entries);
    expect(moveDockEntry(entries, "missing", 1)).toEqual(entries);
  });

  // 覆盖：隐藏集合里的条目从可见插件坞中剔除，但全部入口列表仍保留。
  test("buildDockEntries filters hidden items", () => {
    const plugins = [makePlugin("local.a", { title: "A" }), makePlugin("local.b", { title: "B" })];
    const hidden = [{ kind: "plugin" as const, id: "local.a" }];
    const visible = buildDockEntries(plugins, [], [], hidden);
    expect(visible.map((entry) => entry.key)).toEqual(["plugin:local.b"]);
    const all = buildAllDockEntries(plugins, [], []);
    expect(all.map((entry) => entry.key)).toEqual(["plugin:local.a", "plugin:local.b"]);
  });

  // 覆盖：卡片仅显示运行中标签，形态固定显示当前/默认模式，预设与 Weblet 标签保留。
  test("dockEntryTags summarizes plugin and preset state", () => {
    const running = makePlugin("local.run", {
      running: true,
      state: "ready",
      running_mode: "dock",
      running_preset_id: "p-00",
      is_weblet: true,
      default_mode: "solo",
    });
    const loading = makePlugin("local.loading", {
      running: true,
      state: "loading",
      running_mode: "solo",
    });
    const idle = makePlugin("local.idle", { default_mode: "solo" });
    const entries = buildDockEntries([running, loading, idle], [], []);
    expect(dockEntryTags(entries[0]!, "办公")).toEqual([
      { kind: "running" },
      { kind: "mode", mode: "dock" },
      { kind: "preset", presetName: "办公" },
      { kind: "weblet" },
    ]);
    expect(dockEntryTags(entries[1]!)).toEqual([
      { kind: "running" },
      { kind: "mode", mode: "solo" },
    ]);
    expect(dockEntryTags(entries[2]!)).toEqual([{ kind: "mode", mode: "solo" }]);
    const presetEntries = buildDockEntries(
      [],
      [
        makePreset("p-00", { running: true, mode: "solo", running_place: "embedded" }),
        makePreset("p-01", { running: true, mode: "dock", running_place: "wallpaper" }),
        makePreset("p-02", { running: false, mode: "solo" }),
      ],
      [],
    );
    expect(dockEntryTags(presetEntries[0]!)).toEqual([
      { kind: "preset" },
      { kind: "running" },
      { kind: "mode", mode: "dock" },
    ]);
    expect(dockEntryTags(presetEntries[1]!)).toEqual([
      { kind: "preset" },
      { kind: "running" },
      { kind: "mode", mode: "wallpaper" },
    ]);
    expect(dockEntryTags(presetEntries[2]!)).toEqual([
      { kind: "preset" },
      { kind: "mode", mode: "solo" },
    ]);
  });
});
