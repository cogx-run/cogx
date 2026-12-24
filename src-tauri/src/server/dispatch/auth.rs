// `requestAuth` API 分派：请求宿主弹出当前插件的授权提示窗，不能直接授予权限。

use std::sync::Arc;

use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;
use crate::window::WindowRequest;

/// 处理 `requestAuth`：2 秒内重复调用返回成功但不重复弹窗，每分钟最多 10 次。
pub(super) async fn handle_request_auth(
    state: &Arc<ServerState>,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    _params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    state
        .core
        .call(move |core| {
            core.request_window(WindowRequest::OpenAuthPrompt {
                workspace_id,
                plugin_id,
            })
        })
        .await?;
    Ok(json!({ "ok": true }))
}
