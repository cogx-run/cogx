// 宿主工作区资源管理器 API：从工作区窗口令牌识别所属工作区，读取目录与只读文件预览。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::host_api::WorkspaceFileListParams;
use cogx_core::contract::host_api::WorkspaceFileReadParams;
use cogx_core::contract::host_api::WorkspaceFileSearchParams;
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
