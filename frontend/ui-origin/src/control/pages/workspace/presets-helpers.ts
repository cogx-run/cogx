// 分屏预设页的纯辅助逻辑：布局槽位数、展示文案、占用判断与表单入参拼装。

import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetInput } from "@cogx/shared/types/PresetInput";
import type { PresetLayout } from "@cogx/shared/types/PresetLayout";
import type { PresetView } from "@cogx/shared/types/PresetView";
import { findPluginById } from "@src/ui/lookup";

/// 组件传入的翻译函数签名：只需要按 key 与命名参数取文案。
export type PresetsTranslate = (key: string, named?: Record<string, unknown>) => string;

/// 布局下拉选项：布局值与本地化文案。
export interface PresetLayoutOption {
  value: PresetLayout;
  label: string;
}

// 生成布局下拉选项：布局值与当前语言的展示名称。
export function presetLayoutOptions(t: PresetsTranslate): PresetLayoutOption[] {
  return [
    { value: "two", label: t("workspacePresets.layoutTwo") },
    { value: "three", label: t("workspacePresets.layoutThree") },
    { value: "four", label: t("workspacePresets.layoutFour") },
  ];
}

// 布局对应的面板槽位数量：两分屏 2 个、三分屏 3 个、四分屏 4 个。
export function slotCountOf(layout: PresetLayout): number {
  if (layout === "two") {
    return 2;
  }
  if (layout === "three") {
    return 3;
  }
  return 4;
}

// 按布局值查下拉选项里的本地化名称；未知布局原样返回。
export function layoutLabel(layout: PresetLayout, options: PresetLayoutOption[]): string {
  for (const option of options) {
    if (option.value === layout) {
      return option.label;
    }
  }
  return layout;
}

// 按插件标识取展示标题；找不到时退回插件标识。
export function pluginTitle(pluginId: string, plugins: PluginViewModel[]): string {
  const plugin = findPluginById(plugins, pluginId);
  return plugin !== null ? plugin.title : pluginId;
}

// 生成预设槽位摘要文本，用于列表展示。
export function slotSummary(
  preset: PresetView,
  plugins: PluginViewModel[],
  t: PresetsTranslate,
): string {
  const parts: string[] = [];
  preset.panel_slots.forEach((pluginId, index) => {
    if (pluginId !== null) {
      parts.push(
        t("workspacePresets.slotLabel", {
          index: index + 1,
          title: pluginTitle(pluginId, plugins),
        }),
      );
    }
  });
  for (const pluginId of preset.solo_slots) {
    parts.push(t("workspacePresets.soloSlotLabel", { title: pluginTitle(pluginId, plugins) }));
  }
  if (parts.length === 0) {
    return t("workspacePresets.emptySlots");
  }
  return parts.join(" / ");
}

// 判断某个插件是否已占用在当前表单的其它槽位。
export function usedElsewhere(
  pluginId: string,
  panelIndex: number | null,
  soloIndex: number | null,
  panelSlots: Array<string | null>,
  soloSlots: string[],
): boolean {
  if (panelIndex === null && soloIndex === null) {
    return false;
  }
  for (let index = 0; index < panelSlots.length; index += 1) {
    if (index !== panelIndex && panelSlots[index] === pluginId) {
      return true;
    }
  }
  for (let index = 0; index < soloSlots.length; index += 1) {
    if (index !== soloIndex && soloSlots[index] === pluginId) {
      return true;
    }
  }
  return false;
}

// 按当前表单字段拼装保存入参；空 Solo 槽位在提交前过滤。
export function buildPresetInput(
  editingId: string | null,
  name: string,
  mode: PresetInput["mode"],
  layout: PresetLayout,
  panelSlots: Array<string | null>,
  soloSlots: string[],
): PresetInput {
  return {
    preset_id: editingId,
    name: name.trim(),
    mode,
    layout,
    panel_slots: panelSlots.slice(),
    solo_slots: soloSlots.filter((id) => id.length > 0),
  };
}
