// 分屏预设域宿主 API：列表、保存、删除、打开与重开槽位。

import type { PluginView } from "@cogx/shared/types/PluginView";
import type { PresetInput } from "@cogx/shared/types/PresetInput";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { HostTransport } from "@cogx/host-api/transport";
import type { PresetApi } from "@cogx/host-api/host-types";
import type {
  PluginResult,
  PresetDeleteResult,
  PresetListResult,
  PresetResult,
} from "@cogx/host-api/host-wire";

// 创建分屏预设域客户端：方法名与 wire 的 preset.* 一一对应。
export function createPresetApi(transport: HostTransport): PresetApi {
  return {
    async list(workspaceId: string): Promise<PresetView[]> {
      const result = await transport.request<PresetListResult>("preset.list", {
        workspace_id: workspaceId,
      });
      return result.presets;
    },

    async save(workspaceId: string, preset: PresetInput): Promise<PresetView> {
      const result = await transport.request<PresetResult>("preset.save", {
        workspace_id: workspaceId,
        preset,
      });
      return result.preset;
    },

    async delete(workspaceId: string, presetId: string): Promise<boolean> {
      const result = await transport.request<PresetDeleteResult>("preset.delete", {
        workspace_id: workspaceId,
        preset_id: presetId,
      });
      return result.removed;
    },

    async open(workspaceId: string, presetId: string): Promise<PresetView> {
      const result = await transport.request<PresetResult>("preset.open", {
        workspace_id: workspaceId,
        preset_id: presetId,
      });
      return result.preset;
    },

    async reopenSlot(workspaceId: string, presetId: string, pluginId: string): Promise<PluginView> {
      const result = await transport.request<PluginResult>("preset.reopen_slot", {
        workspace_id: workspaceId,
        preset_id: presetId,
        plugin_id: pluginId,
      });
      return result.plugin;
    },
  };
}
