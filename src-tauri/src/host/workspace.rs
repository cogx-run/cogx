// 宿主工作区 API：列出、详情、登记、合并更新、打开、关闭、注销、移动、重新定位、排序与打开目录。

use std::path::Path;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::OkResult;
use cogx_core::contract::SortOrder;
use cogx_core::contract::SortRule;
use cogx_core::contract::WorkspaceCloseParams;
use cogx_core::contract::WorkspaceCollectionResult;
use cogx_core::contract::WorkspaceCreateParams;
use cogx_core::contract::WorkspaceIdParams;
use cogx_core::contract::WorkspaceListParams;
use cogx_core::contract::WorkspaceListResult;
use cogx_core::contract::WorkspacePathCheckParams;
use cogx_core::contract::WorkspacePathCheckResult;
use cogx_core::contract::WorkspacePathParams;
use cogx_core::contract::WorkspaceReorderParams;
use cogx_core::contract::WorkspaceResult;
use cogx_core::contract::WorkspaceUpdateParams;
use cogx_core::contract::WorkspaceView;
use cogx_core::contract::apply_sort;
use cogx_core::contract::matches_search;
use cogx_core::contract::normalize_search;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 列出工作区及打开状态：支持按名称/短 ID/路径搜索，按登记顺序、名称、短 ID 或最近打开时间排序与分页。
pub(super) async fn handle_workspace_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceListParams = parse_params(params, "workspace.list")?;
    let mut workspaces = state.core.call(|core| core.list_workspaces()).await??;
    if let Some(needle) = normalize_search(parsed.search.as_deref()) {
        workspaces.retain(|workspace| {
            matches_search(
                &[
                    workspace.workspace_id.as_str(),
                    &workspace.name,
                    &workspace.path,
                ],
                &needle,
            )
        });
    }
    let rules: [SortRule<WorkspaceView>; 4] = [
        SortRule {
            keys: &["default"],
            default_order: SortOrder::Asc,
            compare: None,
        },
        SortRule {
            keys: &["name"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| left.name.cmp(&right.name)),
        },
        SortRule {
            keys: &["id"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| left.workspace_id.cmp(&right.workspace_id)),
        },
        SortRule {
            keys: &["last_opened"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| {
                left.last_opened_at
                    .unwrap_or(i64::MIN)
                    .cmp(&right.last_opened_at.unwrap_or(i64::MIN))
            }),
        },
    ];
    apply_sort(
        &mut workspaces,
        parsed.sort.as_deref(),
        parsed.order,
        &rules,
        "workspace",
    )?;
    let window = resolve_page(parsed.page, parsed.page_size);
    let (page_workspaces, total, has_more) = paginate(workspaces, window);
    result_value(WorkspaceListResult {
        workspaces: page_workspaces,
        page: window.page,
        page_size: window.page_size,
        total,
        has_more,
    })
}

/// 读取单个工作区资源。
pub(super) async fn handle_workspace_detail(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "workspace.detail")?;
    let workspace_id = parsed.workspace_id;
    let workspace = state
        .core
        .call(move |core| {
            let record = {
                let registry = core.workspace().registry();
                registry.record_or_not_found(&workspace_id)?
            };
            let open = core.is_workspace_open(&workspace_id);
            Ok::<_, anyhow::Error>(core.workspace_view(&record, open))
        })
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 检查工作区目录是否可用于登记。
pub(super) async fn handle_workspace_check_path(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspacePathCheckParams = parse_params(params, "workspace.check_path")?;
    let path = parsed.path;
    let result: WorkspacePathCheckResult = state
        .core
        .call(move |core| core.check_workspace_directory(&path))
        .await?;
    result_value(result)
}

/// 登记工作区目录并初始化 `.cogx/`。
pub(super) async fn handle_workspace_create(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceCreateParams = parse_params(params, "workspace.create")?;
    let workspace = state
        .core
        .call(move |core| core.register_workspace(&parsed.path, parsed.name.as_deref()))
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 打开指定工作区并加载运行时。
pub(super) async fn handle_workspace_open(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "workspace.open")?;
    let workspace_id = parsed.workspace_id;
    let workspace = state
        .core
        .call(move |core| core.open_workspace(&workspace_id))
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 合并更新工作区信息与偏好：只改传入的字段，返回最新工作区资源。
pub(super) async fn handle_workspace_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceUpdateParams = parse_params(params, "workspace.update")?;
    let workspace = state
        .core
        .call(move |core| core.update_workspace(&parsed))
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 关闭指定工作区主窗；不关闭 Solo、独立预设与独立 Dock 等独立窗口。
pub(super) async fn handle_workspace_close(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceCloseParams = parse_params(params, "workspace.close")?;
    let workspace_id = parsed.workspace_id;
    let stop_plugins = parsed.stop_plugins.unwrap_or(false);
    let workspace = state
        .core
        .call(move |core| core.close_workspace_main_window(&workspace_id, stop_plugins))
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 注销工作区：移除索引并回收短 ID，磁盘文件保留。
pub(super) async fn handle_workspace_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "workspace.delete")?;
    let workspace_id = parsed.workspace_id;
    state
        .core
        .call(move |core| core.unregister_workspace(&workspace_id))
        .await??;
    result_value(OkResult { ok: true })
}

/// 移动工作区目录并更新索引。
pub(super) async fn handle_workspace_move(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspacePathParams = parse_params(params, "workspace.move")?;
    let workspace = state
        .core
        .call(move |core| core.move_workspace(&parsed.workspace_id, Path::new(&parsed.path)))
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 重新定位失效工作区。
pub(super) async fn handle_workspace_relocate(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspacePathParams = parse_params(params, "workspace.relocate")?;
    let workspace = state
        .core
        .call(move |core| core.relocate_workspace(&parsed.workspace_id, Path::new(&parsed.path)))
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 重排工作区顺序；数组顺序即启动顺序。
pub(super) async fn handle_workspace_reorder(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceReorderParams = parse_params(params, "workspace.reorder")?;
    let workspaces = state
        .core
        .call(move |core| core.reorder_workspaces(&parsed.workspace_ids))
        .await??;
    result_value(WorkspaceCollectionResult { workspaces })
}

/// 用工作区设置的程序（可多选）打开工作区目录。
pub(super) async fn handle_workspace_open_dir(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "workspace.open_dir")?;
    let workspace_id = parsed.workspace_id;
    let record = state
        .core
        .call(move |core| {
            let registry = core.workspace().registry();
            registry.record_or_not_found(&workspace_id)
        })
        .await??;
    let path = Path::new(&record.path);
    if !path.is_dir() {
        return Err(
            CogxError::not_found(format!("directory is unavailable: {}", path.display())).into(),
        );
    }
    let meta = cogx_core::read_workspace_meta(path);
    let apps = if meta.preferences.open_with.is_empty() {
        vec!["explorer".to_string()]
    } else {
        meta.preferences.open_with
    };
    let scan_enabled = state.app_handle.is_some();
    let service = std::sync::Arc::clone(&state.launchers);
    let launchers = tokio::task::spawn_blocking(move || service.list(scan_enabled))
        .await
        .map_err(|error| CogxError::internal(format!("failed to resolve launchers: {error}")))?;
    let mut failures: Vec<String> = Vec::new();
    for app_id in &apps {
        let launcher = launchers.iter().find(|item| &item.launcher_id == app_id);
        let Some(launcher) = launcher else {
            failures.push(format!("{app_id}: launcher not found"));
            continue;
        };
        if let Err(error) =
            crate::platform::launcher::launch(launcher, path, state.app_handle.as_ref())
        {
            failures.push(format!("{app_id}: {error}"));
        }
    }
    if !failures.is_empty() {
        return Err(CogxError::internal(format!(
            "failed to open workspace: {}",
            failures.join("; ")
        ))
        .into());
    }
    result_value(OkResult { ok: true })
}
