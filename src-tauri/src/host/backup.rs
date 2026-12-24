// 宿主备份 API：安全备份列表、回退与过期清理。

use std::sync::Arc;

use cogx_core::contract::BackupCleanupParams;
use cogx_core::contract::BackupListParams;
use cogx_core::contract::BackupRestoreParams;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// 列出备份快照：控制中心可查全部，工作区窗口只能查本工作区。
pub(super) fn handle_backup_list(state: &ServerState, params: Value) -> anyhow::Result<Value> {
    let parsed: BackupListParams = parse_params(params, "backup.list")?;
    let backups =
        state.list_plugin_backups(parsed.workspace_id.as_ref(), parsed.plugin_id.as_ref())?;
    Ok(json!({ "backups": backups }))
}

/// 回退插件源码到指定备份快照。
pub(super) fn handle_backup_restore(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: BackupRestoreParams = parse_params(params, "backup.restore")?;
    state
        .core
        .restore_plugin_backup(&parsed.workspace_id, &parsed.plugin_id, &parsed.name)?;
    Ok(json!({ "restored": true }))
}

/// 清理插件过期备份：按保留条数或天数删除。
pub(super) fn handle_backup_cleanup(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: BackupCleanupParams = parse_params(params, "backup.cleanup")?;
    let result = state.cleanup_plugin_backups(
        &parsed.workspace_id,
        &parsed.plugin_id,
        parsed.keep_count,
        parsed.older_than_days,
    )?;
    Ok(serde_json::to_value(result)?)
}
