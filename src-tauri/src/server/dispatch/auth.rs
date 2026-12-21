// `requestAuth` API 分派：请求宿主弹出当前插件的授权提示窗，不能直接授予权限。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::RateDecision;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::rate_limit::AUTH_REQUEST_RULE;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;
use crate::window::WindowRequest;

/// 处理 `requestAuth`：2 秒内重复调用返回成功但不重复弹窗，每分钟最多 10 次。
pub(super) fn handle_request_auth(
    state: &Arc<ServerState>,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    _params: Value,
) -> anyhow::Result<Value> {
    let decision =
        state.check_rate_limit(workspace_id, plugin_id, "requestAuth", AUTH_REQUEST_RULE);
    match decision {
        RateDecision::RateLimited { first_in_window } => {
            state.log_rate_limited(
                workspace_id,
                plugin_id,
                "requestAuth",
                "limit=10 window=60s interval=2000ms",
                first_in_window,
            );
            return Err(
                CogxError::new(ErrorCode::RateLimited, "requestAuth rate limit exceeded").into(),
            );
        }
        RateDecision::Merge => return Ok(json!({ "ok": true })),
        RateDecision::Allow => {}
    }
    state.request_window(WindowRequest::OpenAuthPrompt {
        workspace_id: workspace_id.clone(),
        plugin_id: plugin_id.clone(),
    });
    Ok(json!({ "ok": true }))
}
