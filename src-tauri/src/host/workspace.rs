// 宿主工作区 API：列出已登记工作区、登记新目录、打开与关闭工作区运行时。

use std::sync::Arc;

use cogx_core::contract::WorkspaceId;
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

/// `workspace.set_open_on_startup` 入参。
#[derive(Debug, Deserialize)]
struct WorkspaceStartupParams {
    workspace_id: String,
    open_on_startup: bool,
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
