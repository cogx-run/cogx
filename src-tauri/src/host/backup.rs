// 宿主备份 API：插件与主题备份的列表、回退与过期清理。

use std::sync::Arc;

use cogx_core::contract::BackupCleanupParams;
use cogx_core::contract::BackupListParams;
use cogx_core::contract::BackupListResult;
use cogx_core::contract::BackupRestoreParams;
use cogx_core::contract::BackupRestoreResult;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 列出备份快照：可按工作区、类别与目标标识过滤。
pub(super) async fn handle_backup_list(
    state: &ServerState,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: BackupListParams = parse_params(params, "backup.list")?;
    let backups = state
        .core
        .call(move |core| {
            core.list_backups(
                parsed.workspace_id.as_ref(),
                parsed.kind,
                parsed.target_id.as_deref(),
            )
        })
        .await??;
    result_value(BackupListResult { backups })
}

/// 回退插件源码或主题到指定备份快照。
pub(super) async fn handle_backup_restore(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: BackupRestoreParams = parse_params(params, "backup.restore")?;
    state
        .core
        .call(move |core| {
            core.restore_backup(
                parsed.kind,
                parsed.workspace_id.as_ref(),
                &parsed.target_id,
                &parsed.name,
            )
        })
        .await??;
    result_value(BackupRestoreResult { restored: true })
}

/// 清理过期备份：按保留条数或天数删除。
pub(super) async fn handle_backup_cleanup(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: BackupCleanupParams = parse_params(params, "backup.cleanup")?;
    let result = state
        .core
        .call(move |core| {
            core.cleanup_backups(
                parsed.kind,
                parsed.workspace_id.as_ref(),
                &parsed.target_id,
                parsed.keep_count,
                parsed.older_than_days,
            )
        })
        .await??;
    result_value(result)
}
