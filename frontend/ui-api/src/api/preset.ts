// 分屏预设域宿主 API：列表、详情、保存、删除、打开与重开槽位。

import type { PresetInput } from "@cogx/shared/types/PresetInput";
import type { PresetView } from "@cogx/shared/types/PresetView";
import type { HostTransport } from "@cogx/ui-api/transport";
import type { PresetApi } from "@cogx/ui-api/host-types";
import type { PresetDeleteResult, PresetListResult, PresetResult } from "@cogx/ui-api/host-wire";

// 创建分屏预设域客户端：方法名与 wire 的 preset.* 一一对应。
export function createPresetApi(transport: HostTransport): PresetApi {
  return {
    async list(workspaceId: string): Promise<PresetView[]> {
      const result = await transport.request<PresetListResult>("preset.list", {
        workspace_id: workspaceId,
      });
      return result.presets;
    },

    async detail(workspaceId: string, presetId: string): Promise<PresetView> {
      const result = await transport.request<PresetResult>("preset.detail", {
        workspace_id: workspaceId,
        preset_id: presetId,
      });
      return result.preset;
    },

    async set(workspaceId: string, preset: PresetInput): Promise<PresetView> {
      const result = await transport.request<PresetResult>("preset.set", {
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

    async reopenSlot(workspaceId: string, presetId: string, pluginId: string): Promise<void> {
      await transport.request("preset.reopen_slot", {
        workspace_id: workspaceId,
        preset_id: presetId,
        plugin_id: pluginId,
      });
    },
  };
}
