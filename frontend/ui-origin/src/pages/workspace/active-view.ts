// 工作区主窗标签保留判定与推送事件解析。

import type { PluginViewModel } from "@src/ui/plugin-model";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

// 判断插件标签是否应继续保留：已安装、已收藏、已启用、运行中且非 Solo/预设归属。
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

// 判断预设标签是否应继续保留：存在、运行中且嵌入主窗。
export function shouldKeepPresetView(preset: PresetView | null): boolean {
  return preset !== null && preset.running && preset.running_place === "embedded";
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
