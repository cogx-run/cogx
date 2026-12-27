// 场景预设辅助单元测试：槽位数、布局文案、摘要、占用判断与保存入参。

import { describe, expect, test } from "bun:test";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import {
  buildPresetInput,
  layoutLabel,
  presetLayoutOptions,
  slotCountOf,
  slotSummary,
  usedElsewhere,
} from "@src/control/pages/workspace/presets-helpers";

// 构造插件视图测试数据。
function buildPlugin(pluginId: string, title: string): PluginViewModel {
  return {
    plugin_id: pluginId,
    source: "local",
    plugin_name: pluginId,
    title,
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
    quota_mb: 1024,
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
    domain: `${pluginId}.localhost`,
    meta: null,
    record: null,
    author: "",
    keywords: [],
  };
}

// 构造场景预设测试数据。
function buildPreset(): PresetView {
  return {
    preset_id: "p-00",
    name: "办公",
    mode: "dock",
    layout: "two",
    panel_slots: ["local.a", null],
    solo_slots: ["local.b"],
    running: false,
    running_place: null,
  };
}

describe("presets-helpers", () => {
  // 覆盖：布局槽位数、下拉选项与布局文案映射。
  test("布局与槽位辅助", () => {
    expect(slotCountOf("two")).toBe(2);
    expect(slotCountOf("three")).toBe(3);
    expect(slotCountOf("four")).toBe(4);
    const t = (key: string) => key;
    const options = presetLayoutOptions(t);
    expect(options.map((item) => item.value)).toEqual(["two", "three", "four"]);
    expect(layoutLabel("three", options)).toBe("workspacePresets.layoutThree");
    expect(layoutLabel("two", [])).toBe("two");
  });

  // 覆盖：槽位摘要、占用判断与保存入参拼装。
  test("摘要与保存入参", () => {
    const plugins = [buildPlugin("local.a", "A"), buildPlugin("local.b", "B")];
    const preset = buildPreset();
    const t = (key: string, named?: Record<string, unknown>) => `${key}:${named?.["title"] ?? ""}`;
    expect(slotSummary(preset, plugins, t)).toBe(
      "workspacePresets.slotLabel:A / workspacePresets.soloSlotLabel:B",
    );
    expect(usedElsewhere("local.a", 0, null, ["local.a", null], [])).toBe(false);
    expect(usedElsewhere("local.a", 1, null, ["local.a", null], [])).toBe(true);
    expect(usedElsewhere("local.b", null, 0, ["local.a", null], ["local.b"])).toBe(false);
    expect(usedElsewhere("local.a", null, null, ["local.a"], ["local.b"])).toBe(false);
    expect(
      buildPresetInput("p-00", " 办公 ", "dock", "two", ["local.a", null], ["local.b", ""]),
    ).toEqual({
      preset_id: "p-00",
      name: "办公",
      mode: "dock",
      layout: "two",
      panel_slots: ["local.a", null],
      solo_slots: ["local.b"],
    });
  });
});
