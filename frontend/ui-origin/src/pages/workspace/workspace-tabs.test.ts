// 工作区主窗标签模型单元测试：打开去重、关闭相邻激活、拖动排序、保留过滤与初始标签。

import { describe, expect, test } from "bun:test";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { PluginViewModel } from "@src/ui/plugin-model";
import {
  closeWorkspaceTab,
  fileTab,
  initialWorkspaceTabs,
  openWorkspaceTab,
  pluginTab,
  presetTab,
  reconcileWorkspaceTabs,
  reorderWorkspaceTabs,
} from "@src/pages/workspace/workspace-tabs";
import type { WorkspaceTab } from "@src/pages/workspace/workspace-tabs";

// 构造测试插件视图。
function makePlugin(id: string, overrides: Partial<PluginViewModel> = {}): PluginViewModel {
  return {
    plugin_id: id,
    source: "local",
    plugin_name: id.split(".")[1] ?? "plugin",
    title: id,
    description: "",
    version: "1.0.0",
    icon: null,
    icon_path: null,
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
function makePreset(id: string, overrides: Partial<PresetView> = {}): PresetView {
  return {
    preset_id: id,
    name: id,
    mode: "dock",
    layout: "two",
    panel_slots: [null, null],
    solo_slots: [],
    running: false,
    running_place: null,
    ...overrides,
  };
}

describe("workspace-tabs", () => {
  // 覆盖：同标识标签只追加一次，已存在时返回原数组。
  test("opens a tab once", () => {
    const tabs: WorkspaceTab[] = [];
    const opened = openWorkspaceTab(tabs, pluginTab("local.a"));
    expect(opened.map((tab) => tab.id)).toEqual(["plugin:local.a"]);
    expect(openWorkspaceTab(opened, pluginTab("local.a"))).toBe(opened);
    expect(
      openWorkspaceTab(opened, fileTab("readme.md", "readme.md")).map((tab) => tab.id),
    ).toEqual(["plugin:local.a", "file:readme.md"]);
  });

  // 覆盖：关闭激活标签优先激活右侧相邻，其次左侧；关闭非激活标签保持当前激活。
  test("closes active tab and activates neighbor", () => {
    const tabs: WorkspaceTab[] = [
      pluginTab("local.a"),
      presetTab("p-00"),
      fileTab("readme.md", "readme.md"),
    ];
    const closedActive = closeWorkspaceTab(tabs, "preset:p-00", "preset:p-00");
    expect(closedActive.tabs.map((tab) => tab.id)).toEqual(["plugin:local.a", "file:readme.md"]);
    expect(closedActive.activeId).toBe("file:readme.md");
    const closedLast = closeWorkspaceTab(tabs, "file:readme.md", "file:readme.md");
    expect(closedLast.activeId).toBe("preset:p-00");
    const closedInactive = closeWorkspaceTab(tabs, "plugin:local.a", "preset:p-00");
    expect(closedInactive.activeId).toBe("plugin:local.a");
    expect(closedInactive.tabs.map((tab) => tab.id)).toEqual(["plugin:local.a", "file:readme.md"]);
    const closedOnly = closeWorkspaceTab(
      [pluginTab("local.a")],
      "plugin:local.a",
      "plugin:local.a",
    );
    expect(closedOnly).toEqual({ tabs: [], activeId: null });
  });

  // 覆盖：按给定标识顺序重排，未出现的标签按原顺序追加到末尾。
  test("reorders tabs by ids and appends missing", () => {
    const tabs: WorkspaceTab[] = [pluginTab("local.a"), pluginTab("local.b"), presetTab("p-00")];
    const reordered = reorderWorkspaceTabs(tabs, ["preset:p-00", "unknown", "plugin:local.a"]);
    expect(reordered.map((tab) => tab.id)).toEqual([
      "preset:p-00",
      "plugin:local.a",
      "plugin:local.b",
    ]);
  });

  // 覆盖：插件与预设按保留判定过滤，文件标签始终保留，被移除插件标识返回给调用方清理 iframe。
  test("reconciles tabs and reports removed plugins", () => {
    const tabs: WorkspaceTab[] = [
      pluginTab("local.a"),
      pluginTab("local.b"),
      presetTab("p-00"),
      fileTab("readme.md", "readme.md"),
    ];
    const result = reconcileWorkspaceTabs(
      tabs,
      (pluginId) => pluginId === "local.a",
      () => false,
    );
    expect(result.tabs.map((tab) => tab.id)).toEqual(["plugin:local.a", "file:readme.md"]);
    expect(result.removedPluginIds).toEqual(["local.b"]);
  });

  // 覆盖：初始标签只包含运行中的嵌入预设与运行中的 Dock 插件，Solo、预设归属与已停止的不进入。
  test("builds initial tabs for embedded presets and running dock plugins", () => {
    const presets = [
      makePreset("p-01", { running: true, running_place: "embedded" }),
      makePreset("p-02", { running: true, running_place: "window" }),
      makePreset("p-03"),
    ];
    const plugins = [
      makePlugin("local.dock", { running: true, running_mode: "dock" }),
      makePlugin("local.solo", { running: true, running_mode: "solo" }),
      makePlugin("local.preset", {
        running: true,
        running_mode: "dock",
        running_preset_id: "p-01",
      }),
      makePlugin("local.stopped"),
    ];
    const tabs = initialWorkspaceTabs(presets, plugins);
    expect(tabs.map((tab) => tab.id)).toEqual(["preset:p-01", "plugin:local.dock"]);
  });
});
