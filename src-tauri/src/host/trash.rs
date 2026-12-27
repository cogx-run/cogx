// 宿主回收站 API：列表、软删除、复原、彻底删除与清空。

use std::sync::Arc;

use cogx_core::TRASH_WARN_BYTES;
use cogx_core::contract::RemovedResult;
use cogx_core::contract::SortOrder;
use cogx_core::contract::TrashEmptyResult;
use cogx_core::contract::TrashEntryParams;
use cogx_core::contract::TrashEntryResult;
use cogx_core::contract::TrashListParams;
use cogx_core::contract::TrashListView;
use cogx_core::contract::TrashSoftDeleteParams;
use cogx_core::contract::WorkspaceIdParams;
use cogx_core::contract::contains_search;
use cogx_core::contract::normalize_search;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
use cogx_core::time::now_unix_ms;

use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 列出回收站条目、全量占用与标黄阈值：支持搜索、排序与分页。
pub(super) async fn handle_trash_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: TrashListParams = parse_params(params, "trash.list")?;
    let snapshot = state
        .core
        .call(move |core| {
            let runtime = core.workspace_data_runtime(&parsed.workspace_id)?;
            Ok::<_, anyhow::Error>(runtime.trash().snapshot())
        })
        .await??;
    let mut entries = snapshot.entries;
    if let Some(needle) = normalize_search(parsed.search.as_deref()) {
        entries.retain(|entry| {
            let haystack = format!("{} {}", entry.trash_name, entry.original_path);
            contains_search(&haystack, &needle)
        });
    }
    let sort_key = parsed.sort.as_deref().unwrap_or("default");
    let order = parsed.order;
    match sort_key {
        "default" | "deleted" => {
            let descending = order.unwrap_or(SortOrder::Desc) == SortOrder::Desc;
            entries.sort_by(|left, right| {
                let base = left
                    .deleted_at
                    .cmp(&right.deleted_at)
                    .then_with(|| left.trash_name.cmp(&right.trash_name));
                if descending { base.reverse() } else { base }
            });
        }
        "name" => {
            let descending = order.unwrap_or(SortOrder::Asc) == SortOrder::Desc;
            entries.sort_by(|left, right| {
                let base = left.trash_name.cmp(&right.trash_name);
                if descending { base.reverse() } else { base }
            });
        }
        "size" => {
            let descending = order.unwrap_or(SortOrder::Desc) == SortOrder::Desc;
            entries.sort_by(|left, right| {
                let base = left.size_bytes.cmp(&right.size_bytes);
                if descending { base.reverse() } else { base }
            });
        }
        other => {
            return Err(cogx_core::CogxError::invalid_argument(format!(
                "unsupported trash sort: {other}"
            ))
            .into());
        }
    }
    let window = resolve_page(parsed.page, parsed.page_size);
    let (page_entries, total, has_more) = paginate(entries, window);
    let view = TrashListView {
        entries: page_entries,
        total_bytes: snapshot.size_bytes,
        warn_bytes: TRASH_WARN_BYTES,
        page: window.page,
        page_size: window.page_size,
        total,
        has_more,
    };
    result_value(view)
}

/// 把工作区里的用户文件或目录软删除到回收站。
pub(super) async fn handle_trash_soft_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: TrashSoftDeleteParams = parse_params(params, "trash.soft_delete")?;
    let workspace_id = parsed.workspace_id;
    let log_workspace = workspace_id.clone();
    let entry = state
        .core
        .call(move |core| {
            let runtime = core.workspace_data_runtime(&workspace_id)?;
            runtime.trash().soft_delete(&parsed.path, now_unix_ms())
        })
        .await??;
    state.logger().log_system(
        "info",
        Some(&log_workspace),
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
    result_value(TrashEntryResult { entry })
}

/// 按原路径把回收站条目复原回工作区；原位置被占用时不覆盖。
pub(super) async fn handle_trash_restore(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: TrashEntryParams = parse_params(params, "trash.restore")?;
    let log_workspace = parsed.workspace_id.clone();
    let entry = state
        .core
        .call(move |core| {
            let runtime = core.workspace_data_runtime(&parsed.workspace_id)?;
            runtime.trash().restore(&parsed.trash_name)
        })
        .await??;
    state.logger().log_system(
        "info",
        Some(&log_workspace),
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
    result_value(TrashEntryResult { entry })
}

/// 彻底删除单个回收站条目；条目不存在时返回 removed = false。
pub(super) async fn handle_trash_purge(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: TrashEntryParams = parse_params(params, "trash.purge")?;
    let log_workspace = parsed.workspace_id.clone();
    let log_trash_name = parsed.trash_name.clone();
    let removed = state
        .core
        .call(move |core| {
            let runtime = core.workspace_data_runtime(&parsed.workspace_id)?;
            runtime.trash().purge(&parsed.trash_name)
        })
        .await??;
    state.logger().log_system(
        "info",
        Some(&log_workspace),
        None,
        "trash.manage",
        "PURGED",
        Some(format!("trash_name={log_trash_name} removed={removed}").as_str()),
    );
    result_value(RemovedResult { removed })
}

/// 清空回收站并返回清理的条目数。
pub(super) async fn handle_trash_empty(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "trash.empty")?;
    let log_workspace = parsed.workspace_id.clone();
    let removed = state
        .core
        .call(move |core| {
            let runtime = core.workspace_data_runtime(&parsed.workspace_id)?;
            runtime.trash().empty()
        })
        .await??;
    state.logger().log_system(
        "info",
        Some(&log_workspace),
        None,
        "trash.manage",
        "EMPTIED",
        Some(format!("removed={removed}").as_str()),
    );
    result_value(TrashEmptyResult { removed })
}
