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
  await api.plugin.open({ workspace_id: workspaceId, plugin_id: pluginId });
}

// 打开场景预设并返回更新后的预设视图。
export async function openWorkspacePreset(
  api: HostApi,
  workspaceId: string,
  presetId: string,
): Promise<PresetView> {
  const result = await api.preset.open({ workspace_id: workspaceId, preset_id: presetId });
  return result.preset;
}

// 关闭场景预设及其槽位实例。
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
  await api.preset.reopen_slot({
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
  await api.window.open_control_settings({
    workspace_id: workspaceId,
    plugin_id: pluginId,
    panel: "plugins",
  });
}

// 打开控制中心并定位到该工作区设置页。
export async function openWorkspaceSettings(api: HostApi, workspaceId: string): Promise<void> {
  await api.window.open_control_settings({ workspace_id: workspaceId, panel: "prefs" });
}

// 以指定形态启动或重启插件：运行中切换形态，未运行按目标形态启动。
export async function restartPluginInMode(
  api: HostApi,
  workspaceId: string,
  plugin: PluginViewModel,
  mode: "solo" | "dock",
): Promise<void> {
  if (!plugin.running) {
    await api.plugin.open({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      mode,
    });
    return;
  }
  if (plugin.running_mode === mode) {
    await api.plugin.open({ workspace_id: workspaceId, plugin_id: plugin.plugin_id });
    return;
  }
  await api.plugin.runtime.window.switch_mode({
    workspace_id: workspaceId,
    plugin_id: plugin.plugin_id,
    mode,
  });
}
