// 宿主回收站 API：列表、软删除、复原、彻底删除与清空。

use std::sync::Arc;

use cogx_core::TRASH_WARN_BYTES;
use cogx_core::contract::WorkspaceId;
use cogx_core::time::now_unix_ms;

use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::params::parse_workspace_id;
use super::parse_params;
use crate::state::ServerState;

/// `trash.soft_delete` 入参：工作区内待删除的相对路径。
#[derive(Debug, Deserialize)]
struct SoftDeleteParams {
    /// 目标工作区短 ID。
    workspace_id: String,
    /// 相对工作区根的待删除路径。
    path: String,
}

/// `trash.restore` 与 `trash.purge` 共用的条目定位入参。
#[derive(Debug, Deserialize)]
struct TrashEntryParams {
    /// 目标工作区短 ID。
    workspace_id: String,
    /// 回收站内的实际文件名。
    trash_name: String,
}

/// 列出回收站条目、总体积与标黄阈值。
pub(super) fn handle_trash_list(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "trash.list")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let snapshot = runtime.trash.snapshot();
    Ok(json!({
        "entries": snapshot.entries,
        "size_bytes": snapshot.size_bytes,
        "warn_bytes": TRASH_WARN_BYTES,
    }))
}

/// 把工作区里的用户文件或目录软删除到回收站。
pub(super) fn handle_trash_soft_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SoftDeleteParams = parse_params(params, "trash.soft_delete")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let entry = runtime.trash.soft_delete(&parsed.path, now_unix_ms())?;
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        None,
        "trash.manage",
        "SOFT_DELETED",
        Some(
            format!(
                "trash_name={} original_path={}",
                entry.trash_name, entry.original_path
            )
            .as_str(),
        ),
    );
    Ok(json!({ "entry": entry }))
}

/// 按原路径把回收站条目复原回工作区；原位置被占用时不覆盖。
pub(super) fn handle_trash_restore(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, trash_name) = parse_entry_target(params, "trash.restore")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let entry = runtime.trash.restore(&trash_name)?;
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        None,
        "trash.manage",
        "RESTORED",
        Some(
            format!(
                "trash_name={} original_path={}",
                entry.trash_name, entry.original_path
            )
            .as_str(),
        ),
    );
    Ok(json!({ "entry": entry }))
}

/// 彻底删除单个回收站条目；条目不存在时返回 removed = false。
pub(super) fn handle_trash_purge(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let (workspace_id, trash_name) = parse_entry_target(params, "trash.purge")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let removed = runtime.trash.purge(&trash_name)?;
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        None,
        "trash.manage",
        "PURGED",
        Some(format!("trash_name={trash_name} removed={removed}").as_str()),
    );
    Ok(json!({ "removed": removed }))
}

/// 清空回收站并返回清理的条目数。
pub(super) fn handle_trash_empty(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "trash.empty")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let removed = runtime.trash.empty()?;
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        None,
        "trash.manage",
        "EMPTIED",
        Some(format!("removed={removed}").as_str()),
    );
    Ok(json!({ "removed": removed }))
}

// 解析工作区与回收站条目名。
fn parse_entry_target(params: Value, method: &str) -> anyhow::Result<(WorkspaceId, String)> {
    let parsed: TrashEntryParams = parse_params(params, method)?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    Ok((workspace_id, parsed.trash_name))
}
