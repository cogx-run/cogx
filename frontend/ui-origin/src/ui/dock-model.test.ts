// 程序坞数据模型单元测试：可见项过滤、独立排序与重排回写。

import { describe, expect, test } from "bun:test";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import {
  buildAllDockEntries,
  buildDockEntries,
  buildDockItemsAfterReorder,
  moveDockEntry,
} from "@src/ui/dock-model";

// 构造测试插件视图。
function makePlugin(
  id: string,
  title: string,
  overrides: Partial<PluginViewModel> = {},
): PluginViewModel {
  return {
    plugin_id: id,
    source: "local",
    plugin_name: id.split(".")[1] ?? "plugin",
    title,
    description: "",
    version: "1.0.0",
    icon: null,
    icon_data_url: null,
    default_mode: "dock",
    is_weblet: false,
    navbar: false,
    configurable: false,
    open_with_workspace: false,
    authorized_network: false,
    authorized_workspace: false,
    code_bytes: 0,
    data_bytes: 0,
    installed: true,
    favorited: true,
    enabled: true,
    auto_reload: false,
    running: false,
    running_mode: null,
    running_preset_id: null,
    state: null,
    domain: `${id}.localhost`,
    meta: null,
    record: null,
    author: "",
    keywords: [],
    ...overrides,
  };
}

// 构造测试预设视图。
function makePreset(id: string, name: string): PresetView {
  return {
    preset_id: id,
    name,
    mode: "dock",
    layout: "two",
    panel_slots: [null, null],
    solo_slots: [],
    running: false,
    running_place: null,
  };
}

describe("dock-model", () => {
  // 覆盖：仅收藏且启用的已安装插件可见（无论形态）；预设全部可见；dock.items 优先，其余按清单追加。
  test("buildDockEntries orders by items and appends remaining", () => {
    const plugins = [
      makePlugin("local.dock", "Dock"),
      makePlugin("local.solo", "Solo", {
        default_mode: "solo",
        running: true,
        running_mode: "solo",
      }),
      makePlugin("local.off", "Off", { enabled: false }),
      makePlugin("local.missing", "Missing", { installed: false }),
      makePlugin("local.unfav", "Unfav", { favorited: false }),
    ];
    const presets = [makePreset("p-00", "办公"), makePreset("p-01", "三分")];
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
    const plugins = [makePlugin("local.a", "A"), makePlugin("local.b", "B")];
    const presets = [makePreset("p-00", "P")];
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
    const plugins = [makePlugin("local.a", "A"), makePlugin("local.b", "B")];
    const entries = buildDockEntries(plugins, [], []);
    expect(moveDockEntry(entries, "plugin:local.b", -1).map((entry) => entry.key)).toEqual([
      "plugin:local.b",
      "plugin:local.a",
    ]);
    expect(moveDockEntry(entries, "plugin:local.a", -1)).toEqual(entries);
    expect(moveDockEntry(entries, "missing", 1)).toEqual(entries);
  });

  // 覆盖：隐藏集合里的条目从可见程序坞中剔除，但全部入口列表仍保留。
  test("buildDockEntries filters hidden items", () => {
    const plugins = [makePlugin("local.a", "A"), makePlugin("local.b", "B")];
    const hidden = [{ kind: "plugin" as const, id: "local.a" }];
    const visible = buildDockEntries(plugins, [], [], hidden);
    expect(visible.map((entry) => entry.key)).toEqual(["plugin:local.b"]);
    const all = buildAllDockEntries(plugins, [], []);
    expect(all.map((entry) => entry.key)).toEqual(["plugin:local.a", "plugin:local.b"]);
  });
});
