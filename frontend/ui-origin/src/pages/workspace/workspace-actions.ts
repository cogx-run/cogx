// 工作区主窗数据与动作：统一调用宿主 API，页面只处理状态与渲染。

import type { DockConfig } from "@cogx/shared/types/DockConfig";
import type { DockItem } from "@cogx/shared/types/DockItem";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { HostApi } from "@cogx/ui-api/host-types";
import { loadPluginModels } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";

/// 主窗一次刷新的数据快照。
export interface WorkspaceDataSnapshot {
  plugins: PluginViewModel[];
  presets: PresetView[];
  dock: DockConfig;
}

// 并行读取工作区的插件模型、预设与程序坞配置。
export async function loadWorkspaceData(
  api: HostApi,
  workspaceId: string,
): Promise<WorkspaceDataSnapshot> {
  const [plugins, presets, dock] = await Promise.all([
    loadPluginModels(api, workspaceId),
    api.preset.list(workspaceId),
    api.dock.get(workspaceId),
  ]);
  return { plugins, presets, dock };
}

// 保存程序坞条目顺序并返回最新配置。
export async function saveWorkspaceDock(
  api: HostApi,
  workspaceId: string,
  dock: DockConfig,
  items: DockItem[],
): Promise<DockConfig> {
  return api.dock.set(workspaceId, { ...dock, items });
}

// 打开插件实例；最新运行状态由调用方刷新数据后读取。
export async function openWorkspacePlugin(
  api: HostApi,
  workspaceId: string,
  pluginId: string,
): Promise<void> {
  await api.plugin.open(workspaceId, pluginId);
}

// 打开分屏预设并返回更新后的预设视图。
export async function openWorkspacePreset(
  api: HostApi,
  workspaceId: string,
  presetId: string,
): Promise<PresetView> {
  return api.preset.open(workspaceId, presetId);
}

// 重开预设中缺失的插件槽位。
export async function reopenWorkspacePresetSlot(
  api: HostApi,
  workspaceId: string,
  presetId: string,
  pluginId: string,
): Promise<void> {
  await api.preset.reopenSlot(workspaceId, presetId, pluginId);
}

// 关闭当前插件实例。
export async function closeWorkspacePlugin(
  api: HostApi,
  workspaceId: string,
  pluginId: string,
): Promise<void> {
  await api.plugin.close(workspaceId, pluginId);
}
