// 备份域宿主 API：插件与主题备份的列表、回退与过期清理。

import type { BackupCleanupResult } from "@cogx/shared/types/BackupCleanupResult";
import type { BackupView } from "@cogx/shared/types/BackupView";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { HostTransport } from "@cogx/ui-api/transport";
import type {
  BackupApi,
  BackupCleanupOptions,
  BackupListQuery,
  BackupTarget,
} from "@cogx/ui-api/host-types";
import type { BackupListResult, BackupRestoreResult } from "@cogx/ui-api/host-wire";

// 把备份目标转成 wire 形状；主题备份省略 workspace_id 表示全局。
function buildBackupTarget(target: BackupTarget): { [key: string]: JsonValue } {
  const params: { [key: string]: JsonValue } = {
    kind: target.kind,
    target_id: target.targetId,
  };
  if (target.workspaceId !== undefined) {
    params["workspace_id"] = target.workspaceId;
  }
  return params;
}

// 创建备份域客户端：方法名与 wire 的 backup.* 一一对应。
export function createBackupApi(transport: HostTransport): BackupApi {
  return {
    async list(query?: BackupListQuery): Promise<BackupView[]> {
      const params: { [key: string]: JsonValue } = {};
      if (query?.workspaceId !== undefined) {
        params["workspace_id"] = query.workspaceId;
      }
      if (query?.kind !== undefined) {
        params["kind"] = query.kind;
      }
      if (query?.targetId !== undefined) {
        params["target_id"] = query.targetId;
      }
      const result = await transport.request<BackupListResult>("backup.list", params);
      return result.backups;
    },

    async restore(target: BackupTarget, name: string): Promise<boolean> {
      const params = buildBackupTarget(target);
      params["name"] = name;
      const result = await transport.request<BackupRestoreResult>("backup.restore", params);
      return result.restored;
    },

    async cleanup(
      target: BackupTarget,
      options: BackupCleanupOptions,
    ): Promise<BackupCleanupResult> {
      const params = buildBackupTarget(target);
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
