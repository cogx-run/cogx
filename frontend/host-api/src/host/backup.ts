// 宿主备份 API 客户端：安全备份列表、回退与过期清理。

import type { BackupCleanupResult } from "@shared/types/BackupCleanupResult";
import type { PluginBackupView } from "@shared/types/PluginBackupView";
import type { HostTransport } from "@host-api/transport";
import type {
  BackupCleanupOptions,
  BackupListResult,
  BackupRestoreResult,
} from "@host-api/host-types";

// 创建备份域宿主 API 客户端。
export function createBackupHostApi(transport: HostTransport) {
  async function listBackups(workspaceId?: string, pluginId?: string): Promise<PluginBackupView[]> {
    const params: Record<string, string> = {};
    if (workspaceId !== undefined) {
      params["workspace_id"] = workspaceId;
    }
    if (pluginId !== undefined) {
      params["plugin_id"] = pluginId;
    }
    const result = await transport.request<BackupListResult>("backup.list", params);
    return result.backups;
  }

  async function restoreBackup(
    workspaceId: string,
    pluginId: string,
    name: string,
  ): Promise<boolean> {
    const result = await transport.request<BackupRestoreResult>("backup.restore", {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      name,
    });
    return result.restored;
  }

  async function cleanupBackups(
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
  }

  return { listBackups, restoreBackup, cleanupBackups };
}
