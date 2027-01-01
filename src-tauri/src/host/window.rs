//! 宿主自绘标题栏的窗口控制：最小化、切换最大化、关闭、拖动与状态读取。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ControlSettingsOpenParams;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginId;
use cogx_core::contract::WindowAlwaysOnTopParams;
use cogx_core::contract::WindowResizeDirection;
use cogx_core::contract::WindowStartResizeDraggingParams;
use cogx_core::contract::WindowStateResult;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::TokenIdentity;
use cogx_core::runtime::WindowRequest;
use serde_json::Value;
use serde_json::json;
use tauri::Manager;
use tauri::WebviewWindow;

use super::ok_result;
use super::result_value;
use crate::state::ServerState;

// 按令牌绑定的当前宿主窗口取 WebviewWindow；无窗口层或窗口不存在时报错。
fn current_window(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
) -> anyhow::Result<WebviewWindow> {
    let app = state
        .app_handle
        .as_ref()
        .ok_or_else(|| CogxError::new(ErrorCode::NotSupported, "window layer is unavailable"))?;
    let label = identity
        .window_label()
        .ok_or_else(|| CogxError::new(ErrorCode::InvalidArgument, "window_label is required"))?;
    app.get_webview_window(label)
        .ok_or_else(|| CogxError::new(ErrorCode::NotFound, "window is not open").into())
}

/// 最小化当前宿主窗口。
pub(super) async fn handle_window_minimize(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
) -> anyhow::Result<Value> {
    let window = current_window(state, identity)?;
    crate::window::controls::minimize(&window)?;
    ok_result()
}

/// 切换当前宿主窗口最大化/还原，并返回最新状态与平台。
pub(super) async fn handle_window_toggle_maximize(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
) -> anyhow::Result<Value> {
    let window = current_window(state, identity)?;
    let next = crate::window::controls::toggle_maximize(&window)?;
    result_value(WindowStateResult {
        maximized: next,
        platform: crate::platform::window::current_platform().to_string(),
    })
}

/// 关闭当前宿主窗口，走各窗口既有的关闭收尾流程。
pub(super) async fn handle_window_close(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
) -> anyhow::Result<Value> {
    let window = current_window(state, identity)?;
    crate::window::controls::close(&window)?;
    ok_result()
}

/// 开始拖动当前宿主窗口。
pub(super) async fn handle_window_start_dragging(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
) -> anyhow::Result<Value> {
    let window = current_window(state, identity)?;
    window
        .start_dragging()
        .map_err(|error| anyhow::anyhow!("failed to start dragging window: {error}"))?;
    ok_result()
}

/// 按页面自绘热区的方向开始缩放当前宿主窗口（独立 Dock 等无边框窗口使用）。
///
/// 缩放接口只挂在 `tauri::Window` 上，`WebviewWindow` 没有转发方法，因此从内嵌 Webview 取原生窗口。
pub(super) async fn handle_window_start_resize_dragging(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    parsed: WindowStartResizeDraggingParams,
) -> anyhow::Result<Value> {
    let direction = resize_direction(parsed.direction);
    let webview_window = current_window(state, identity)?;
    webview_window
        .as_ref()
        .window()
        .start_resize_dragging(direction)
        .map_err(|error| anyhow::anyhow!("failed to start resizing window: {error}"))?;
    ok_result()
}

// 把契约里的缩放方向映射为 Tauri 运行时方向枚举。
fn resize_direction(direction: WindowResizeDirection) -> tauri_runtime::ResizeDirection {
    match direction {
        WindowResizeDirection::North => tauri_runtime::ResizeDirection::North,
        WindowResizeDirection::South => tauri_runtime::ResizeDirection::South,
        WindowResizeDirection::East => tauri_runtime::ResizeDirection::East,
        WindowResizeDirection::West => tauri_runtime::ResizeDirection::West,
        WindowResizeDirection::NorthEast => tauri_runtime::ResizeDirection::NorthEast,
        WindowResizeDirection::NorthWest => tauri_runtime::ResizeDirection::NorthWest,
        WindowResizeDirection::SouthEast => tauri_runtime::ResizeDirection::SouthEast,
        WindowResizeDirection::SouthWest => tauri_runtime::ResizeDirection::SouthWest,
    }
}

/// 设置当前宿主窗口置顶状态（独立 Dock 窗口标题栏置顶按钮使用）。
pub(super) async fn handle_window_set_always_on_top(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    parsed: WindowAlwaysOnTopParams,
) -> anyhow::Result<Value> {
    let window = current_window(state, identity)?;
    window
        .set_always_on_top(parsed.always_on_top)
        .map_err(|error| anyhow::anyhow!("failed to set always on top: {error}"))?;
    ok_result()
}

/// 读取当前宿主窗口状态与平台标识。
pub(super) async fn handle_window_state(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
) -> anyhow::Result<Value> {
    let window = current_window(state, identity)?;
    let maximized = crate::window::controls::is_maximized(&window)?;
    result_value(WindowStateResult {
        maximized,
        platform: crate::platform::window::current_platform().to_string(),
    })
}

/// 打开控制中心并定位到 CogX 工坊首页。
pub(super) async fn handle_window_open_workshop(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    open_workshop(state).await
}

/// 打开并定位 CogX 工坊：ui-api 的 `view.open_workshop` 与快捷键动作共用这一条业务路径。
pub(crate) async fn open_workshop(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let data = json!({
        "workspace_id": "",
        "plugin_id": null,
        "preset_id": null,
        "panel": "workshop-home",
    });
    open_control_located(
        state,
        "global",
        None,
        None,
        data,
        "panel=workshop-home".to_string(),
        None,
    )
    .await?;
    ok_result()
}

/// 打开控制中心并定位到指定工作区页面；插件定位由 `view.settings_requested` 推送携带。
///
/// Rust 在打开窗口前把控制中心主题上下文切到目标工作区，首次 HTML 直接注入该工作区主题；
/// 控制中心已打开时同时推送一次 `theme.links_changed`，避免沿用上一次的全局主题。
pub(super) async fn handle_window_open_control_settings(
    state: &Arc<ServerState>,
    parsed: ControlSettingsOpenParams,
) -> anyhow::Result<Value> {
    let panel = parsed.panel.unwrap_or_else(|| "prefs".to_string());
    let workspace_id = parsed.workspace_id.clone();
    let data = json!({
        "workspace_id": parsed.workspace_id.as_str(),
        "plugin_id": parsed.plugin_id.as_ref().map(|id| id.as_str()),
        "preset_id": parsed.preset_id.as_ref().map(|id| id.as_str()),
        "panel": panel,
    });
    let detail = format!(
        "workspace={} plugin={} panel={panel}",
        workspace_id.as_str(),
        parsed
            .plugin_id
            .as_ref()
            .map(|id| id.as_str())
            .unwrap_or("")
    );
    open_control_located(
        state,
        "workspace",
        Some(&workspace_id),
        parsed.plugin_id.as_ref(),
        data,
        detail,
        None,
    )
    .await?;
    ok_result()
}

/// 打开控制中心并跳转到指定定位面板：切主题上下文、写定位日志、推送主题链接并请求开窗。
///
/// 四处定位入口（工坊、工作区设置、插件设置、授权弹窗）共用这一条路径；
/// `auth_label` 非空时在开窗后同时关闭对应的授权弹窗。
pub(crate) async fn open_control_located(
    state: &Arc<ServerState>,
    domain: &str,
    workspace_id: Option<&WorkspaceId>,
    plugin_id: Option<&PluginId>,
    panel_data: Value,
    detail: String,
    auth_label: Option<String>,
) -> anyhow::Result<()> {
    {
        let mut guard = cogx_core::lock_recover(&state.control_theme_context);
        guard.update(domain.to_string(), workspace_id.cloned());
    }
    state.logger().log_system(
        "info",
        workspace_id,
        plugin_id,
        "control.locate",
        "OK",
        Some(detail.as_str()),
    );
    let port = state.port;
    let theme_workspace = workspace_id.cloned();
    state
        .core
        .call(move |core| {
            core.emit_settings_open(panel_data);
            crate::server::theme::push_theme_links(
                core,
                port,
                theme_workspace.as_ref(),
                Some(cogx_core::CONTROL_WINDOW_LABEL),
            );
            core.request_window(WindowRequest::OpenControl);
            if let Some(label) = auth_label {
                core.request_window(WindowRequest::CloseAuthDialog {
                    window_label: label,
                });
            }
        })
        .await?;
    Ok(())
}
