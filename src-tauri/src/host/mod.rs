//! 宿主 API 分发：宿主令牌直达的方法表，按资源分组。
//!
//! 宿主方法不做授权判定，错误只带 `code` 与 `message`，不带 `action_url`。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::HostError;
use serde_json::Value;

use crate::state::ServerState;

mod plugin;
mod workspace;

/// 分发一条宿主请求；未知方法返回 NOT_SUPPORTED。
pub(crate) fn dispatch_host(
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
