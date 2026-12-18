// 宿主工作区 API：列出已登记工作区、登记新目录、打开与关闭工作区运行时。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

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

pub(super) fn handle_workspace_list(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let workspaces = state.list_workspaces()?;
    Ok(json!({ "workspaces": workspaces }))
}

pub(super) fn handle_workspace_register(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceRegisterParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid workspace.register params: {error}"))
    })?;
    let workspace =
        state.register_workspace(&parsed.path, parsed.name.as_deref(), parsed.open_on_startup)?;
    Ok(json!({ "workspace": workspace }))
}

pub(super) fn handle_workspace_open(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.open")?;
    let workspace = state.open_workspace(&workspace_id)?;
    Ok(json!({ "workspace": workspace }))
}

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
    let parsed: WorkspaceIdParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid {method} params: {error}"))
    })?;
    WorkspaceId::parse(&parsed.workspace_id)
}
