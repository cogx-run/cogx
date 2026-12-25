// 工作区主窗激活视图纯逻辑：视图保留判定、初始激活选择与推送事件解析。

import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

/// 当前激活视图：普通插件 iframe、嵌入主窗的场景预设或空首页。
export type ActiveView =
  | { kind: "plugin"; pluginId: string }
  | { kind: "preset"; presetId: string }
  | null;

// 判断插件视图是否应继续保活：已安装、已收藏、已启用、运行中且非 Solo/预设归属。
export function shouldKeepPluginView(plugin: PluginViewModel | null): boolean {
  if (plugin === null) {
    return false;
  }
  return (
    plugin.installed &&
    plugin.favorited &&
    plugin.enabled &&
    plugin.running &&
    plugin.running_preset_id === null &&
    plugin.running_mode !== "solo"
  );
}

// 判断预设视图是否应继续保活：存在、运行中且嵌入主窗。
export function shouldKeepPresetView(preset: PresetView | null): boolean {
  return preset !== null && preset.running && preset.running_place === "embedded";
}

// 当前没有激活视图时按顺序挑选：先第一个运行中的嵌入预设，再第一个保活的插件。
export function pickInitialActiveView(
  presets: PresetView[],
  plugins: PluginViewModel[],
): ActiveView {
  for (const preset of presets) {
    if (shouldKeepPresetView(preset)) {
      return { kind: "preset", presetId: preset.preset_id };
    }
  }
  for (const plugin of plugins) {
    if (shouldKeepPluginView(plugin)) {
      return { kind: "plugin", pluginId: plugin.plugin_id };
    }
  }
  return null;
}

// 从推送数据中读取工作区短 ID；非对象或字段类型不符返回 null。
export function pushWorkspaceId(data: JsonValue): string | null {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return null;
  }
  const value = data["workspace_id"];
  if (typeof value !== "string") {
    return null;
  }
  return value;
}

// 从 preset-focus 推送读取目标预设 ID；工作区不匹配或字段缺失返回 null。
export function pushPresetFocusId(data: JsonValue, workspaceId: string): string | null {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return null;
  }
  if (data["workspace_id"] !== workspaceId) {
    return null;
  }
  const presetId = data["preset_id"];
  if (typeof presetId !== "string" || presetId.length === 0) {
    return null;
  }
  return presetId;
}
