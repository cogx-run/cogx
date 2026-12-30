// 宿主备份 API：插件与主题备份的列表、回退与过期清理。

use std::sync::Arc;

use cogx_core::contract::BackupCleanupParams;
use cogx_core::contract::BackupDeleteParams;
use cogx_core::contract::BackupDeleteResult;
use cogx_core::contract::BackupKind;
use cogx_core::contract::BackupListParams;
use cogx_core::contract::BackupListResult;
use cogx_core::contract::BackupRestoreParams;
use cogx_core::contract::BackupRestoreResult;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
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
    let mut backups = state
        .core
        .call(move |core| {
            core.list_backups(
                parsed.workspace_id.as_ref(),
                parsed.kind,
                parsed.target_id.as_deref(),
            )
        })
        .await??;
    backups.sort_by(|left, right| {
        let kind_order = backup_kind_rank(left.kind).cmp(&backup_kind_rank(right.kind));
        if kind_order != std::cmp::Ordering::Equal {
            return kind_order;
        }
        let left_workspace = left
            .workspace_id
            .as_ref()
            .map(|id| id.as_str())
            .unwrap_or("");
        let right_workspace = right
            .workspace_id
            .as_ref()
            .map(|id| id.as_str())
            .unwrap_or("");
        if left_workspace != right_workspace {
            return left_workspace.cmp(right_workspace);
        }
        if left.target_id != right.target_id {
            return left.target_id.cmp(&right.target_id);
        }
        if left.timestamp_ms != right.timestamp_ms {
            return right.timestamp_ms.cmp(&left.timestamp_ms);
        }
        right.name.cmp(&left.name)
    });
    let window = resolve_page(parsed.page, parsed.page_size);
    let (page_backups, total, has_more) = paginate(backups, window);
    result_value(BackupListResult {
        backups: page_backups,
        page: window.page,
        page_size: window.page_size,
        total,
        has_more,
    })
}

// 备份列表排序：插件在前、主题在后，与页面分组顺序保持一致。
fn backup_kind_rank(kind: BackupKind) -> u8 {
    match kind {
        BackupKind::Plugin => 0,
        BackupKind::Theme => 1,
    }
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

/// 删除单份源码备份快照。
pub(super) async fn handle_backup_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: BackupDeleteParams = parse_params(params, "backup.delete")?;
    state
        .core
        .call(move |core| {
            core.delete_backup(
                parsed.kind,
                parsed.workspace_id.as_ref(),
                &parsed.target_id,
                &parsed.name,
            )
        })
        .await??;
    result_value(BackupDeleteResult { deleted: true })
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
