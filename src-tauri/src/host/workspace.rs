// 宿主工作区 API：列出已登记工作区、登记新目录、打开与关闭工作区运行时、
// 重命名、注销、移动、重新定位、排序与打开工作区目录。

use std::path::Path;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;
use tauri_plugin_opener::OpenerExt;

use super::params::parse_workspace_id;
use super::parse_params;
use crate::state::ServerState;

/// `workspace.register` 入参。
#[derive(Debug, Deserialize)]
struct WorkspaceRegisterParams {
    path: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    open_on_startup: bool,
}

/// `workspace.set_open_on_startup` 入参。
#[derive(Debug, Deserialize)]
struct WorkspaceStartupParams {
    workspace_id: String,
    open_on_startup: bool,
}

/// `workspace.rename` 入参。
#[derive(Debug, Deserialize)]
struct WorkspaceRenameParams {
    workspace_id: String,
    name: String,
}

/// `workspace.move` / `workspace.relocate` 入参。
#[derive(Debug, Deserialize)]
struct WorkspacePathParams {
    workspace_id: String,
    path: String,
}

/// `workspace.reorder` 入参。
#[derive(Debug, Deserialize)]
struct WorkspaceReorderParams {
    workspace_ids: Vec<String>,
}

/// 列出工作区及打开状态；工作区窗口只能看到自身工作区，控制中心看全部。
pub(super) fn handle_workspace_list(
    state: &Arc<ServerState>,
    workspace_filter: Option<&WorkspaceId>,
) -> anyhow::Result<Value> {
    let mut workspaces = state.list_workspaces()?;
    if let Some(target) = workspace_filter {
        workspaces.retain(|item| &item.workspace_id == target);
    }
    Ok(json!({ "workspaces": workspaces }))
}

/// 登记工作区目录并初始化 `.cogx/`。
pub(super) fn handle_workspace_register(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceRegisterParams = parse_params(params, "workspace.register")?;
    let workspace =
        state.register_workspace(&parsed.path, parsed.name.as_deref(), parsed.open_on_startup)?;
    Ok(json!({ "workspace": workspace }))
}

/// 打开指定工作区并加载运行时。
pub(super) fn handle_workspace_open(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.open")?;
    let workspace = state.open_workspace(&workspace_id)?;
    Ok(json!({ "workspace": workspace }))
}

/// 设置工作区是否随 CogX 启动自动打开。
pub(super) fn handle_workspace_set_open_on_startup(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceStartupParams = parse_params(params, "workspace.set_open_on_startup")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let workspace = state.set_workspace_open_on_startup(&workspace_id, parsed.open_on_startup)?;
    Ok(json!({ "workspace": workspace }))
}

/// 关闭指定工作区并结束其运行实例。
pub(super) fn handle_workspace_close(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.close")?;
    let workspace = state.close_workspace(&workspace_id)?;
    Ok(json!({ "workspace": workspace }))
}

/// 重命名工作区显示名；名称必须非空且唯一。
pub(super) fn handle_workspace_rename(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceRenameParams = parse_params(params, "workspace.rename")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let workspace = state.rename_workspace(&workspace_id, &parsed.name)?;
    Ok(json!({ "workspace": workspace }))
}

/// 注销工作区：移除索引并回收短 ID，磁盘文件保留。
pub(super) fn handle_workspace_unregister(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.unregister")?;
    let workspace = state.unregister_workspace(&workspace_id)?;
    Ok(json!({ "workspace": workspace }))
}

/// 移动工作区目录并更新索引。
pub(super) fn handle_workspace_move(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspacePathParams = parse_params(params, "workspace.move")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let workspace = state.move_workspace(&workspace_id, Path::new(&parsed.path))?;
    Ok(json!({ "workspace": workspace }))
}

/// 重新定位失效工作区。
pub(super) fn handle_workspace_relocate(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspacePathParams = parse_params(params, "workspace.relocate")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let workspace = state.relocate_workspace(&workspace_id, Path::new(&parsed.path))?;
    Ok(json!({ "workspace": workspace }))
}

/// 重排工作区顺序；数组顺序即启动顺序。
pub(super) fn handle_workspace_reorder(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceReorderParams = parse_params(params, "workspace.reorder")?;
    let mut ids: Vec<WorkspaceId> = Vec::new();
    for raw in &parsed.workspace_ids {
        ids.push(WorkspaceId::parse(raw)?);
    }
    let workspaces = state.reorder_workspaces(&ids)?;
    Ok(json!({ "workspaces": workspaces }))
}

/// 在系统文件管理器中打开工作区目录。
pub(super) fn handle_workspace_open_dir(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.open_dir")?;
    let path = {
        let registry = match state.workspace_registry.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match registry.record(&workspace_id) {
            Some(record) => record.path,
            None => {
                return Err(CogxError::not_found(format!(
                    "workspace not found: {}",
                    workspace_id.as_str()
                ))
                .into());
            }
        }
    };
    open_directory_in_file_manager(state, Path::new(&path))?;
    Ok(json!({ "ok": true }))
}

/// 在系统文件管理器中打开指定目录；无窗口层（测试环境）时静默成功。
pub(super) fn open_directory_in_file_manager(
    state: &Arc<ServerState>,
    path: &Path,
) -> anyhow::Result<()> {
    if !path.is_dir() {
        return Err(
            CogxError::not_found(format!("directory is unavailable: {}", path.display())).into(),
        );
    }
    let Some(app) = &state.app_handle else {
        return Ok(());
    };
    app.opener()
        .open_path(path.to_string_lossy().to_string(), None::<&str>)
        .map_err(|error| {
            CogxError::internal(format!(
                "failed to open directory {}: {error}",
                path.display()
            ))
            .into()
        })
}
