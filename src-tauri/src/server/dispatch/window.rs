// 插件窗口控制：仅一般插件的 Solo 窗口可用；Dock iframe 与 Weblet 返回 NOT_SUPPORTED。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginId;
use serde_json::Value;
use serde_json::json;
use tauri::Manager;
use tauri::WebviewWindow;

use crate::state::ServerState;

// 按插件域找到当前 Solo 窗口；Dock iframe、Weblet 或窗口未打开时返回 NOT_SUPPORTED。
async fn solo_window(
    state: &Arc<ServerState>,
    plugin_id: &PluginId,
    domain: &str,
) -> anyhow::Result<WebviewWindow> {
    let domain_owned = domain.to_string();
    let entry = state
        .core
        .call(move |core| core.solo_window(&domain_owned))
        .await?;
    let Some(entry) = entry else {
        return Err(CogxError::new(
            ErrorCode::NotSupported,
            "window control only applies to solo windows",
        )
        .into());
    };
    if entry.is_weblet || &entry.plugin_id != plugin_id {
        return Err(CogxError::new(
            ErrorCode::NotSupported,
            "window control only applies to general plugin solo windows",
        )
        .into());
    }
    let app = state
        .app_handle
        .as_ref()
        .ok_or_else(|| CogxError::new(ErrorCode::NotSupported, "window layer is unavailable"))?;
    app.get_webview_window(&entry.label)
        .ok_or_else(|| CogxError::new(ErrorCode::NotFound, "window is not open").into())
}

/// 最小化当前 Solo 窗口。
pub(super) async fn handle_window_minimize(
    state: &Arc<ServerState>,
    plugin_id: &PluginId,
    domain: &str,
) -> anyhow::Result<Value> {
    let window = solo_window(state, plugin_id, domain).await?;
    window
        .minimize()
        .map_err(|error| anyhow::anyhow!("failed to minimize window: {error}"))?;
    Ok(json!({ "ok": true }))
}

/// 切换当前 Solo 窗口最大化/还原。
pub(super) async fn handle_window_toggle_maximize(
    state: &Arc<ServerState>,
    plugin_id: &PluginId,
    domain: &str,
) -> anyhow::Result<Value> {
    let window = solo_window(state, plugin_id, domain).await?;
    let maximized = window
        .is_maximized()
        .map_err(|error| anyhow::anyhow!("failed to read window state: {error}"))?;
    if maximized {
        window
            .unmaximize()
            .map_err(|error| anyhow::anyhow!("failed to unmaximize window: {error}"))?;
    } else {
        window
            .maximize()
            .map_err(|error| anyhow::anyhow!("failed to maximize window: {error}"))?;
    }
    window_state_json(&window)
}

/// 切换当前 Solo 窗口全屏/退出全屏。
pub(super) async fn handle_window_toggle_fullscreen(
    state: &Arc<ServerState>,
    plugin_id: &PluginId,
    domain: &str,
) -> anyhow::Result<Value> {
    let window = solo_window(state, plugin_id, domain).await?;
    let fullscreen = window
        .is_fullscreen()
        .map_err(|error| anyhow::anyhow!("failed to read fullscreen state: {error}"))?;
    window
        .set_fullscreen(!fullscreen)
        .map_err(|error| anyhow::anyhow!("failed to toggle fullscreen: {error}"))?;
    window_state_json(&window)
}

/// 关闭当前 Solo 窗口，走正常关闭收尾流程。
pub(super) async fn handle_window_close(
    state: &Arc<ServerState>,
    plugin_id: &PluginId,
    domain: &str,
) -> anyhow::Result<Value> {
    let window = solo_window(state, plugin_id, domain).await?;
    window
        .close()
        .map_err(|error| anyhow::anyhow!("failed to close window: {error}"))?;
    Ok(json!({ "ok": true }))
}

/// 读取当前 Solo 窗口最大化与全屏状态。
pub(super) async fn handle_window_state(
    state: &Arc<ServerState>,
    plugin_id: &PluginId,
    domain: &str,
) -> anyhow::Result<Value> {
    let window = solo_window(state, plugin_id, domain).await?;
    window_state_json(&window)
}

// 组装窗口状态响应：{ maximized, fullscreen }。
fn window_state_json(window: &WebviewWindow) -> anyhow::Result<Value> {
    let maximized = window
        .is_maximized()
        .map_err(|error| anyhow::anyhow!("failed to read window state: {error}"))?;
    let fullscreen = window
        .is_fullscreen()
        .map_err(|error| anyhow::anyhow!("failed to read fullscreen state: {error}"))?;
    Ok(json!({ "maximized": maximized, "fullscreen": fullscreen }))
}
