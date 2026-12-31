// 工作区主窗动作：统一调用宿主 API，页面只处理状态与渲染。

import type { PresetView } from "@cogx/shared/types/PresetView";
import type { HostApi } from "@cogx/ui-api";
import type { PluginViewModel } from "@src/ui/plugin-model";

// 打开插件实例；最新运行状态由调用方刷新数据后读取。
export async function openWorkspacePlugin(
  api: HostApi,
  workspaceId: string,
  pluginId: string,
): Promise<void> {
  await api.plugin.run({ workspace_id: workspaceId, plugin_id: pluginId });
}

// 打开分屏预设并返回更新后的预设视图。
export async function openWorkspacePreset(
  api: HostApi,
  workspaceId: string,
  presetId: string,
): Promise<PresetView> {
  const result = await api.preset.run({ workspace_id: workspaceId, preset_id: presetId });
  return result.preset;
}

// 关闭分屏预设及其槽位实例。
export async function closeWorkspacePreset(
  api: HostApi,
  workspaceId: string,
  presetId: string,
): Promise<void> {
  await api.preset.close({ workspace_id: workspaceId, preset_id: presetId });
}

// 重开预设中缺失的插件槽位。
export async function reopenWorkspacePresetSlot(
  api: HostApi,
  workspaceId: string,
  presetId: string,
  pluginId: string,
): Promise<void> {
  await api.preset.reopen({
    workspace_id: workspaceId,
    preset_id: presetId,
    plugin_id: pluginId,
  });
}

// 关闭当前插件实例。
export async function closeWorkspacePlugin(
  api: HostApi,
  workspaceId: string,
  pluginId: string,
): Promise<void> {
  await api.plugin.close({ workspace_id: workspaceId, plugin_id: pluginId });
}

// 打开控制中心并定位到该工作区的插件管理页。
export async function openPluginSettings(
  api: HostApi,
  workspaceId: string,
  pluginId: string,
): Promise<void> {
  await api.view.open_control_settings({
    workspace_id: workspaceId,
    plugin_id: pluginId,
    panel: "plugins",
  });
}

// 打开控制中心并定位到该工作区的分屏预设页。
export async function openPresetSettings(
  api: HostApi,
  workspaceId: string,
  presetId: string,
): Promise<void> {
  await api.view.open_control_settings({
    workspace_id: workspaceId,
    preset_id: presetId,
    panel: "presets",
  });
}

// 打开控制中心并定位到该工作区设置页。
export async function openWorkspaceSettings(api: HostApi, workspaceId: string): Promise<void> {
  await api.view.open_control_settings({ workspace_id: workspaceId, panel: "prefs" });
}

// 以指定形态运行插件：已运行走彻底重启（保留令牌重载磁盘数据），未运行直接启动。
export async function runWorkspacePluginMode(
  api: HostApi,
  workspaceId: string,
  plugin: PluginViewModel,
  mode: "dock" | "solo" | "wallpaper",
): Promise<void> {
  if (plugin.running) {
    await api.plugin.restart({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      mode,
    });
    return;
  }
  await api.plugin.run({
    workspace_id: workspaceId,
    plugin_id: plugin.plugin_id,
    mode,
  });
}

// 以指定临时模式运行分屏预设：已运行时先关闭再按目标模式重启；wallpaper 走全局槽位轮转。
export async function runWorkspacePresetMode(
  api: HostApi,
  workspaceId: string,
  preset: PresetView,
  mode: "dock" | "solo" | "wallpaper",
): Promise<void> {
  if (preset.running) {
    await api.preset.close({ workspace_id: workspaceId, preset_id: preset.preset_id });
  }
  await api.preset.run({
    workspace_id: workspaceId,
    preset_id: preset.preset_id,
    mode,
  });
}

// 打开控制中心并定位到 CogX 工坊首页。
export async function openWorkshop(api: HostApi): Promise<void> {
  await api.view.open_workshop();
}
