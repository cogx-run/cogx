//! 宿主 API 分发：宿主令牌直达的方法表，按资源分组。
//!
//! 宿主方法不做授权判定，错误只带 `code` 与 `message`，不带 `action_url`。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::HostError;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::state::ServerState;

mod permission;
mod plugin;
mod trash;
mod workspace;

/// 分发一条宿主请求；未知方法返回 NOT_SUPPORTED。
///
/// 同步方法直接返回；导入准备、批量导入与剪贴板导入需要等待阻塞任务，走 await。
pub(crate) async fn dispatch_host(
    state: &Arc<ServerState>,
    method: &str,
    params: Value,
) -> anyhow::Result<Value> {
    match method {
        "workspace.list" => workspace::handle_workspace_list(state),
        "workspace.register" => workspace::handle_workspace_register(state, params),
        "workspace.open" => workspace::handle_workspace_open(state, params),
        "workspace.close" => workspace::handle_workspace_close(state, params),
        "plugin.list" => plugin::handle_plugin_list(state, params),
        "plugin.set_favorite" => plugin::handle_plugin_set_favorite(state, params),
        "plugin.set_enabled" => plugin::handle_plugin_set_enabled(state, params),
        "plugin.open" => plugin::handle_plugin_open(state, params),
        "plugin.close" => plugin::handle_plugin_close(state, params),
        "plugin.prepare_staging" => {
            plugin::import::handle_plugin_prepare_staging(state, params).await
        }
        "plugin.import_staging" => {
            plugin::import::handle_plugin_import_staging(state, params).await
        }
        "plugin.import_clipboard" => {
            plugin::import::handle_plugin_import_clipboard(state, params).await
        }
        "permission.get" => permission::handle_permission_get(state, params),
        "permission.list_dirs" => permission::handle_permission_list_dirs(state, params),
        "permission.set_network" => permission::handle_permission_set_network(state, params),
        "permission.set_workspace" => permission::handle_permission_set_workspace(state, params),
        "permission.set_quota" => permission::handle_permission_set_quota(state, params),
        "trash.list" => trash::handle_trash_list(state, params),
        "trash.soft_delete" => trash::handle_trash_soft_delete(state, params),
        "trash.restore" => trash::handle_trash_restore(state, params),
        "trash.purge" => trash::handle_trash_purge(state, params),
        "trash.empty" => trash::handle_trash_empty(state, params),
        other => Err(CogxError::new(
            ErrorCode::NotSupported,
            format!("method not supported: {other}"),
        )
        .into()),
    }
}

/// 把任意内部错误收口成宿主错误结构，未知错误归 INTERNAL。
pub(crate) fn host_error_from(error: anyhow::Error) -> HostError {
    match error.downcast::<CogxError>() {
        Ok(cogx) => HostError::new(cogx.code, cogx.message),
        Err(other) => HostError::new(ErrorCode::Internal, other.to_string()),
    }
}

/// 解析宿主方法入参：统一把 serde 错误转换成 `INVALID_ARGUMENT` 并带上方法名。
pub(super) fn parse_params<T>(params: Value, method: &str) -> anyhow::Result<T>
where
    T: DeserializeOwned,
{
    serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid {method} params: {error}")).into()
    })
}
