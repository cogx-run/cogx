// 宿主工作区资源管理器 API：从工作区窗口令牌识别所属工作区，读取目录与只读文件预览。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::host_api::WorkspaceFileListParams;
use cogx_core::contract::host_api::WorkspaceFileOpenParams;
use cogx_core::contract::host_api::WorkspaceFileReadParams;
use cogx_core::contract::host_api::WorkspaceFileSearchParams;
use cogx_core::contract::host_api::WorkspaceIdParams;
use cogx_core::contract::host_api::WorkspaceTabTargetParams;
use cogx_core::contract::host_api::WorkspaceTabsCloseAllParams;
use cogx_core::contract::host_api::WorkspaceTabsReorderParams;
use cogx_core::identity::TokenIdentity;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

// 取调用方工作区短 ID；非工作区窗口令牌拒绝。
fn workspace_id_of(identity: &TokenIdentity) -> anyhow::Result<cogx_core::contract::WorkspaceId> {
    match identity.workspace_id() {
        Some(value) => Ok(value.clone()),
        None => Err(CogxError::new(
            ErrorCode::NotSupported,
            "workspace file explorer is only available for workspace windows",
        )
        .into()),
    }
}

/// `workspace.files.list`：列出当前工作区指定目录的单层内容。
pub(super) async fn handle_workspace_files_list(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = workspace_id_of(identity)?;
    let parsed: WorkspaceFileListParams = parse_params(params, "workspace.files.list")?;
    let path = parsed.path;
    let result = state
        .core
        .call(move |core| core.workspace_files_list(&workspace_id, &path))
        .await??;
    result_value(result)
}

/// `workspace.files.read`：读取当前工作区文件的只读预览。
pub(super) async fn handle_workspace_files_read(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = workspace_id_of(identity)?;
    let parsed: WorkspaceFileReadParams = parse_params(params, "workspace.files.read")?;
    let path = parsed.path;
    let result = state
        .core
        .call(move |core| core.workspace_file_preview(&workspace_id, &path))
        .await??;
    result_value(result)
}

/// `workspace.files.search`：搜索当前工作区文件名与文本内容。
pub(super) async fn handle_workspace_files_search(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = workspace_id_of(identity)?;
    let parsed: WorkspaceFileSearchParams = parse_params(params, "workspace.files.search")?;
    let query = parsed.query;
    let limit = parsed.limit;
    let result = state
        .core
        .call(move |core| core.workspace_files_search(&workspace_id, &query, limit))
        .await??;
    result_value(result)
}

/// `workspace.files.open`：由 Rust 解析文件处理器、打开或激活文件标签页并推送变化。
pub(super) async fn handle_workspace_files_open(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = workspace_id_of(identity)?;
    let parsed: WorkspaceFileOpenParams = parse_params(params, "workspace.files.open")?;
    let path = parsed.path;
    let result = state
        .core
        .call(move |core| core.workspace_open_file(&workspace_id, &path))
        .await??;
    result_value(result)
}

/// `workspace.tabs.list`：读取工作区标签页列表与当前激活项。
pub(super) async fn handle_workspace_tabs_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "workspace.tabs.list")?;
    let workspace_id = parsed.workspace_id;
    let result = state
        .core
        .call(move |core| core.workspace_tabs_list(&workspace_id))
        .await??;
    result_value(result)
}

/// `workspace.tabs.activate`：激活工作区指定标签页并推送变化。
pub(super) async fn handle_workspace_tabs_activate(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceTabTargetParams = parse_params(params, "workspace.tabs.activate")?;
    let workspace_id = parsed.workspace_id;
    let tab_id = parsed.tab_id;
    let result = state
        .core
        .call(move |core| core.workspace_tab_activate(&workspace_id, &tab_id))
        .await??;
    result_value(result)
}

/// `workspace.tabs.close`：关闭工作区指定标签页并推送变化。
pub(super) async fn handle_workspace_tabs_close(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceTabTargetParams = parse_params(params, "workspace.tabs.close")?;
    let workspace_id = parsed.workspace_id;
    let tab_id = parsed.tab_id;
    let result = state
        .core
        .call(move |core| core.workspace_tab_close(&workspace_id, &tab_id))
        .await??;
    result_value(result)
}

/// `workspace.tabs.reorder`：调整标签页顺序（仅内存）并推送变化。
pub(super) async fn handle_workspace_tabs_reorder(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceTabsReorderParams = parse_params(params, "workspace.tabs.reorder")?;
    let workspace_id = parsed.workspace_id;
    let tab_ids = parsed.tab_ids;
    let result = state
        .core
        .call(move |core| core.workspace_tabs_reorder(&workspace_id, &tab_ids))
        .await??;
    result_value(result)
}

/// `workspace.tabs.close_all`：关闭工作区全部标签页（含文件预览）并推送变化。
pub(super) async fn handle_workspace_tabs_close_all(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceTabsCloseAllParams = parse_params(params, "workspace.tabs.close_all")?;
    let workspace_id = parsed.workspace_id;
    let result = state
        .core
        .call(move |core| core.workspace_tabs_close_all(&workspace_id))
        .await??;
    result_value(result)
}
