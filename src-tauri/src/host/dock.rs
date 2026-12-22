// 宿主程序坞 API：读取与保存 `dock.json` 配置。

use std::sync::Arc;

use cogx_core::contract::DockConfig;
use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// `dock.get` 入参：工作区短 ID。
#[derive(Debug, Deserialize)]
struct DockGetParams {
    workspace_id: String,
}

/// `dock.save` 入参：工作区短 ID 与完整程序坞配置。
#[derive(Debug, Deserialize)]
struct DockSaveParams {
    workspace_id: String,
    dock: DockConfig,
}

/// 读取工作区程序坞配置。
pub(super) fn handle_dock_get(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: DockGetParams = parse_params(params, "dock.get")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let dock = state.get_dock(&workspace_id)?;
    Ok(json!({ "dock": dock }))
}

/// 保存工作区程序坞配置并按形态切换独立 Dock 窗口。
pub(super) fn handle_dock_save(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: DockSaveParams = parse_params(params, "dock.save")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let dock = state.core.save_dock(&workspace_id, parsed.dock)?;
    Ok(json!({ "dock": dock }))
}
