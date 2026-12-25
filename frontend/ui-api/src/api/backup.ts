// 备份域宿主 API：方法名、入参与返回值与 Rust 契约一一对应。

import type { BackupCleanupParams } from "@cogx/shared/types/BackupCleanupParams";
import type { BackupCleanupResult } from "@cogx/shared/types/BackupCleanupResult";
import type { BackupListParams } from "@cogx/shared/types/BackupListParams";
import type { BackupListResult } from "@cogx/shared/types/BackupListResult";
import type { BackupRestoreParams } from "@cogx/shared/types/BackupRestoreParams";
import type { BackupRestoreResult } from "@cogx/shared/types/BackupRestoreResult";
import type { HostTransport } from "../transport";

/// 备份域 API。
export interface BackupApi {
  list(params?: BackupListParams): Promise<BackupListResult>;
  restore(params: BackupRestoreParams): Promise<BackupRestoreResult>;
  cleanup(params: BackupCleanupParams): Promise<BackupCleanupResult>;
}

// 创建备份域客户端：每个方法直接转发同名 wire 方法。
export function createBackupApi(transport: HostTransport): BackupApi {
  return {
    list: (params: BackupListParams = {}) =>
      transport.request<BackupListResult>("backup.list", params),
    restore: (params: BackupRestoreParams) =>
      transport.request<BackupRestoreResult>("backup.restore", params),
    cleanup: (params: BackupCleanupParams) =>
      transport.request<BackupCleanupResult>("backup.cleanup", params),
  };
}
