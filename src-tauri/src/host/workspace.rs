// 宿主工作区 API：列出已登记工作区、登记新目录、打开与关闭工作区运行时、
// 重命名、注销、移动、重新定位、排序与打开工作区目录。

use std::path::Path;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::WorkspaceUpdateParams;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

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

/// `workspace.move` / `workspace.relocate` 入参。
#[derive(Debug, Deserialize)]
struct WorkspacePathParams {
    workspace_id: WorkspaceId,
    path: String,
}

/// `workspace.reorder` 入参。
#[derive(Debug, Deserialize)]
struct WorkspaceReorderParams {
    workspace_ids: Vec<WorkspaceId>,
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
    let workspace = state.core.open_workspace(&workspace_id)?;
    Ok(json!({ "workspace": workspace }))
}

/// 合并更新工作区信息与偏好：只改传入的字段，返回最新工作区视图。
pub(super) fn handle_workspace_update(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceUpdateParams = parse_params(params, "workspace.update")?;
    if parsed.name.is_none()
        && parsed.open_on_startup.is_none()
        && parsed.clear_auth_on_update.is_none()
        && parsed.external_editor.is_none()
    {
        return Err(CogxError::invalid_argument(
            "workspace.update requires at least one field to update",
        )
        .into());
    }
    let mut current = None;
    if let Some(name) = parsed.name.as_deref() {
        current = Some(state.rename_workspace(&parsed.workspace_id, name)?);
    }
    if let Some(open_on_startup) = parsed.open_on_startup {
        current = Some(
            state
                .core
                .set_workspace_open_on_startup(&parsed.workspace_id, open_on_startup)?,
        );
    }
    if parsed.clear_auth_on_update.is_some() || parsed.external_editor.is_some() {
        current = Some(state.update_workspace_preferences(
            &parsed.workspace_id,
            parsed.clear_auth_on_update,
            parsed.external_editor,
        )?);
    }
    let workspace = match current {
        Some(value) => value,
        None => {
            return Err(CogxError::internal("workspace update produced no result").into());
        }
    };
    Ok(json!({ "workspace": workspace }))
}

/// 关闭指定工作区并结束其运行实例。
pub(super) fn handle_workspace_close(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.close")?;
    let workspace = state.core.close_workspace(&workspace_id)?;
    Ok(json!({ "workspace": workspace }))
}

/// 注销工作区：移除索引并回收短 ID，磁盘文件保留。
pub(super) fn handle_workspace_unregister(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.unregister")?;
    let workspace = state.core.unregister_workspace(&workspace_id)?;
    Ok(json!({ "workspace": workspace }))
}

/// 移动工作区目录并更新索引。
pub(super) fn handle_workspace_move(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspacePathParams = parse_params(params, "workspace.move")?;
    let workspace = state
        .core
        .move_workspace(&parsed.workspace_id, Path::new(&parsed.path))?;
    Ok(json!({ "workspace": workspace }))
}

/// 重新定位失效工作区。
pub(super) fn handle_workspace_relocate(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspacePathParams = parse_params(params, "workspace.relocate")?;
    let workspace = state
        .core
        .relocate_workspace(&parsed.workspace_id, Path::new(&parsed.path))?;
    Ok(json!({ "workspace": workspace }))
}

/// 重排工作区顺序；数组顺序即启动顺序。
pub(super) fn handle_workspace_reorder(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceReorderParams = parse_params(params, "workspace.reorder")?;
    let workspaces = state.reorder_workspaces(&parsed.workspace_ids)?;
    Ok(json!({ "workspaces": workspaces }))
}

/// 用工作区选择的外部编辑器（VS Code / Cursor）打开工作区目录。
pub(super) fn handle_workspace_open_editor(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.open_editor")?;
    let record = {
        let registry = state.workspace().registry();
        match registry.record(&workspace_id) {
            Some(value) => value,
            None => {
                return Err(CogxError::not_found(format!(
                    "workspace not found: {}",
                    workspace_id.as_str()
                ))
                .into());
            }
        }
    };
    let path = Path::new(&record.path);
    if !path.is_dir() {
        return Err(
            CogxError::not_found(format!("directory is unavailable: {}", path.display())).into(),
        );
    }
    let meta = cogx_core::read_workspace_meta(path);
    let editor = meta.preferences.external_editor;
    crate::platform::editor::launch_external_editor(editor, path)?;
    Ok(json!({ "ok": true }))
}

/// 在系统文件管理器中打开工作区目录。
pub(super) fn handle_workspace_open_dir(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.open_dir")?;
    let path = {
        let registry = state.workspace().registry();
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
    crate::platform::opener::open_directory(state.app_handle.as_ref(), Path::new(&path))?;
    Ok(json!({ "ok": true }))
}
