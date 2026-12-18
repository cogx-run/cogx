// 宿主工作区 API：列出已登记工作区、登记新目录、打开与关闭工作区运行时。

use std::sync::Arc;

use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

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

/// 只携带工作区短 ID 的入参（open / close 共用）。
#[derive(Debug, Deserialize)]
struct WorkspaceIdParams {
    workspace_id: String,
}

/// `workspace.set_open_on_startup` 入参。
#[derive(Debug, Deserialize)]
struct WorkspaceStartupParams {
    workspace_id: String,
    open_on_startup: bool,
}

/// 列出全局工作区及打开状态。
pub(super) fn handle_workspace_list(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let workspaces = state.list_workspaces()?;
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

// 解析只带 workspace_id 的入参并校验短 ID 格式。
fn parse_workspace_id(params: Value, method: &str) -> anyhow::Result<WorkspaceId> {
    let parsed: WorkspaceIdParams = parse_params(params, method)?;
    WorkspaceId::parse(&parsed.workspace_id)
}
