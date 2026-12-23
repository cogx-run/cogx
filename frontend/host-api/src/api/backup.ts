// 备份域宿主 API：安全备份列表、回退与过期清理。

import type { BackupCleanupResult } from "@cogx/shared/types/BackupCleanupResult";
import type { PluginBackupView } from "@cogx/shared/types/PluginBackupView";
import type { HostTransport } from "@cogx/host-api/transport";
import type { BackupApi, BackupCleanupOptions } from "@cogx/host-api/host-types";
import type { BackupListResult, BackupRestoreResult } from "@cogx/host-api/host-wire";

// 创建备份域客户端：方法名与 wire 的 backup.* 一一对应。
export function createBackupApi(transport: HostTransport): BackupApi {
  return {
    async list(workspaceId?: string, pluginId?: string): Promise<PluginBackupView[]> {
      const params: Record<string, string> = {};
      if (workspaceId !== undefined) {
        params["workspace_id"] = workspaceId;
      }
      if (pluginId !== undefined) {
        params["plugin_id"] = pluginId;
      }
      const result = await transport.request<BackupListResult>("backup.list", params);
      return result.backups;
    },

    async restore(workspaceId: string, pluginId: string, name: string): Promise<boolean> {
      const result = await transport.request<BackupRestoreResult>("backup.restore", {
        workspace_id: workspaceId,
        plugin_id: pluginId,
        name,
      });
      return result.restored;
    },

    async cleanup(
      workspaceId: string,
      pluginId: string,
      options: BackupCleanupOptions,
    ): Promise<BackupCleanupResult> {
      const params: Record<string, string | number> = {
        workspace_id: workspaceId,
        plugin_id: pluginId,
      };
      if (options.keep_count !== undefined) {
        params["keep_count"] = options.keep_count;
      }
      if (options.older_than_days !== undefined) {
        params["older_than_days"] = options.older_than_days;
      }
      return transport.request<BackupCleanupResult>("backup.cleanup", params);
    },
  };
}
