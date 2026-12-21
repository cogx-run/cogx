// 授权提示窗宿主方法：定位控制中心插件授权页并关闭弹窗自身。

use std::sync::Arc;

use cogx_core::contract::WorkspaceId;
use cogx_core::identity::TokenIdentity;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;
use crate::window::WindowRequest;

/// `permission.open_center` 入参：目标工作区与插件。
#[derive(Debug, serde::Deserialize)]
struct PermissionOpenCenterParams {
    workspace_id: String,
    plugin_id: String,
}

/// 从授权提示窗定位控制中心对应插件的授权面板，并关闭当前提示窗。
pub(super) fn handle_permission_open_center(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionOpenCenterParams = parse_params(params, "permission.open_center")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugin_id = cogx_core::contract::PluginId::parse(&parsed.plugin_id)?;
    state.emit_settings_open(json!({
        "workspace_id": workspace_id.as_str(),
        "plugin_id": plugin_id.as_str(),
        "panel": "permissions",
    }));
    state.request_window(WindowRequest::OpenControlSettings {
        workspace_id,
        plugin_id,
        panel: "permissions".to_string(),
    });
    if let Some(label) = identity.window_label.clone() {
        state.request_window(WindowRequest::CloseAuthDialog {
            window_label: label,
        });
    }
    Ok(json!({ "ok": true }))
}

/// `auth.dismiss`：关闭当前授权提示窗。
pub(super) fn handle_auth_dismiss(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    _params: Value,
) -> anyhow::Result<Value> {
    if let Some(label) = identity.window_label.clone() {
        state.request_window(WindowRequest::CloseAuthDialog {
            window_label: label,
        });
    }
    Ok(json!({ "ok": true }))
}
