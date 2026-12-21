// 分屏预设与独立程序坞配置。

import type { DockConfig } from "@shared/types/DockConfig";
import type { PluginView } from "@shared/types/PluginView";
import type { PresetInput } from "@shared/types/PresetInput";
import type { PresetView } from "@shared/types/PresetView";
import type { HostTransport } from "@host-api/transport";
import type {
  DockResult,
  PluginResult,
  PresetDeleteResult,
  PresetListResult,
  PresetResult,
} from "@host-api/host-types";

// 创建该域宿主 API 客户端。
export function createPresetHostApi(transport: HostTransport) {
  async function listPresets(workspaceId: string): Promise<PresetView[]> {
    const result = await transport.request<PresetListResult>("preset.list", {
      workspace_id: workspaceId,
    });
    return result.presets;
  }

  async function savePreset(workspaceId: string, preset: PresetInput): Promise<PresetView> {
    const result = await transport.request<PresetResult>("preset.save", {
      workspace_id: workspaceId,
      preset,
    });
    return result.preset;
  }

  async function deletePreset(workspaceId: string, presetId: string): Promise<boolean> {
    const result = await transport.request<PresetDeleteResult>("preset.delete", {
      workspace_id: workspaceId,
      preset_id: presetId,
    });
    return result.removed;
  }

  async function openPreset(workspaceId: string, presetId: string): Promise<PresetView> {
    const result = await transport.request<PresetResult>("preset.open", {
      workspace_id: workspaceId,
      preset_id: presetId,
    });
    return result.preset;
  }

  async function reopenPresetSlot(
    workspaceId: string,
    presetId: string,
    pluginId: string,
  ): Promise<PluginView> {
    const result = await transport.request<PluginResult>("preset.reopen_slot", {
      workspace_id: workspaceId,
      preset_id: presetId,
      plugin_id: pluginId,
    });
    return result.plugin;
  }

  async function getDock(workspaceId: string): Promise<DockConfig> {
    const result = await transport.request<DockResult>("dock.get", {
      workspace_id: workspaceId,
    });
    return result.dock;
  }

  async function saveDock(workspaceId: string, dock: DockConfig): Promise<DockConfig> {
    const result = await transport.request<DockResult>("dock.save", {
      workspace_id: workspaceId,
      dock,
    });
    return result.dock;
  }

  return {
    listPresets,
    savePreset,
    deletePreset,
    openPreset,
    reopenPresetSlot,
    getDock,
    saveDock,
  };
}
