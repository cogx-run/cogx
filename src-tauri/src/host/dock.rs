// 宿主程序坞 API：读取与保存 `dock.json` 配置。

use std::sync::Arc;

use cogx_core::contract::DockSetParams;
use cogx_core::contract::WorkspaceIdParams;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// 读取工作区程序坞配置。
pub(super) fn handle_dock_get(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "dock.get")?;
    let workspace_id = parsed.workspace_id;
    let dock = state
        .core
        .call_blocking(move |core| core.get_dock(&workspace_id))??;
    Ok(json!({ "dock": dock }))
}

/// 保存工作区程序坞配置并按形态切换独立 Dock 窗口。
pub(super) fn handle_dock_set(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: DockSetParams = parse_params(params, "dock.set")?;
    let workspace_id = parsed.workspace_id;
    let dock = parsed.dock;
    let saved = state
        .core
        .call_blocking(move |core| core.save_dock(&workspace_id, dock))??;
    Ok(json!({ "dock": saved }))
}
