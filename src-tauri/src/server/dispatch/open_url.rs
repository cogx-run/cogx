// 插件 `openUrl` API 分派：校验目标地址、限流并交给窗口层打开。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::RateDecision;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::open_url::OpenUrlTarget;
use cogx_core::open_url::SettingsPanel;
use cogx_core::open_url::parse_open_url_target;
use cogx_core::rate_limit::OPEN_URL_RULE;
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
pub(super) fn handle_open_url(
    state: &Arc<ServerState>,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: OpenUrlParams = serde_json::from_value(params)
        .map_err(|error| CogxError::invalid_argument(format!("invalid openUrl params: {error}")))?;
    let target = parse_open_url_target(&parsed.url)?;
    let decision = state.check_rate_limit(workspace_id, plugin_id, "openUrl", OPEN_URL_RULE);
    match decision {
        RateDecision::RateLimited { first_in_window } => {
            if first_in_window {
                state.logger.log_system(
                    "warn",
                    Some(workspace_id),
                    Some(plugin_id),
                    "plugin.rate_limit",
                    "RATE_LIMITED",
                    Some("method=openUrl limit=15 window=60s interval=1000ms"),
                );
            }
            return Err(
                CogxError::new(ErrorCode::RateLimited, "openUrl rate limit exceeded").into(),
            );
        }
        RateDecision::Merge => return Ok(json!({ "ok": true })),
        RateDecision::Allow => {}
    }
    match target {
        OpenUrlTarget::External(url) => {
            state.request_window(WindowRequest::OpenExternalUrl { url });
        }
        OpenUrlTarget::Settings {
            workspace_id: target_workspace,
            plugin_id: target_plugin,
            panel,
        } => {
            let panel_text = match panel {
                SettingsPanel::Permissions => "permissions",
                SettingsPanel::Config => "config",
            };
            state.emit_settings_open(json!({
                "workspace_id": target_workspace.as_str(),
                "plugin_id": target_plugin.as_str(),
                "panel": panel_text,
            }));
            state.request_window(WindowRequest::OpenControlSettings {
                workspace_id: target_workspace,
                plugin_id: target_plugin,
                panel: panel_text.to_string(),
            });
        }
    }
    Ok(json!({ "ok": true }))
}
