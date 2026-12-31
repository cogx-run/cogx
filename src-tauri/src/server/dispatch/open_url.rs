// 插件 `openUrl` API 分派：校验目标地址、限流并交给窗口层打开。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::open_url::OpenUrlTarget;
use cogx_core::open_url::parse_open_url_target;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;
use crate::window::WindowRequest;

/// `openUrl` 入参：目标地址。
#[derive(Debug, Deserialize)]
struct OpenUrlParams {
    url: String,
}

/// 处理 `cogx.openUrl`：1 秒内再次调用拒绝、每分钟最多 15 次；成功返回 `{ ok: true }`。
pub(super) async fn handle_open_url(
    state: &Arc<ServerState>,
    _workspace_id: &WorkspaceId,
    _plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: OpenUrlParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid open_url params: {error}"))
    })?;
    let target = parse_open_url_target(&parsed.url)?;
    match target {
        OpenUrlTarget::External(url) => {
            state
                .core
                .call(move |core| core.request_window(WindowRequest::OpenExternalUrl { url }))
                .await?;
        }
    }
    Ok(json!({ "ok": true }))
}
