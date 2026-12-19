//! 宿主窗口：控制中心与工作区主窗的创建、聚焦、关闭与销毁收尾。

use std::sync::Arc;

use cogx_core::address::control_url;
use cogx_core::address::workspace_label;
use cogx_core::address::workspace_url;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindow;
use tauri::WebviewWindowBuilder;
use tauri::WindowEvent;

use super::CONTROL_WINDOW_LABEL;
use super::WindowContext;

// 创建或聚焦控制中心窗口；被托盘隐藏时重新显示并聚焦。
pub fn ensure_control_window(app: &AppHandle, port: u16) -> anyhow::Result<()> {
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.ensure_host_window_token(
            CONTROL_WINDOW_LABEL,
            WindowKind::Control,
            None,
            None,
        )?;
    }
    if let Some(window) = app.get_webview_window(CONTROL_WINDOW_LABEL) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }
    let window = match build_host_window(
        app,
        CONTROL_WINDOW_LABEL,
        &control_url(port),
        "CogX 控制中心",
        1000.0,
        700.0,
    ) {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌。
            if let Some(context) = app.try_state::<WindowContext>() {
                context.server.revoke_host_window(CONTROL_WINDOW_LABEL);
            }
            return Err(error);
        }
    };
    attach_control_window_events(app, &window);
    Ok(())
}

// 控制中心窗口销毁即吊销窗口令牌，重新打开时会重新签发。
fn attach_control_window_events(app: &AppHandle, window: &WebviewWindow) {
    let app_handle = app.clone();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Destroyed) {
            return;
        }
        if let Some(context) = app_handle.try_state::<WindowContext>() {
            context.server.revoke_host_window(CONTROL_WINDOW_LABEL);
        }
    });
}

// 创建或聚焦工作区主窗；同短 ID 只保留一个主窗。
pub fn ensure_workspace_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
    name: &str,
) -> anyhow::Result<()> {
    let label = workspace_label(workspace_id);
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.ensure_host_window_token(
            &label,
            WindowKind::Workspace,
            Some(workspace_id.clone()),
            None,
        )?;
    }
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }
    let title = format!("CogX · {name} ({})", workspace_id.as_str());
    let window = match build_host_window(
        app,
        &label,
        &workspace_url(port, workspace_id),
        &title,
        1120.0,
        760.0,
    ) {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免工作区被误判为仍有存活窗口。
            if let Some(context) = app.try_state::<WindowContext>() {
                context.server.revoke_host_window(&label);
            }
            return Err(error);
        }
    };
    attach_workspace_window_events(app, &window, workspace_id, &label);
    Ok(())
}

// 工作区主窗销毁事件：绑定窗口令牌吊销、Dock 实例终止与空闲自动卸载。
fn attach_workspace_window_events(
    app: &AppHandle,
    window: &WebviewWindow,
    workspace_id: &WorkspaceId,
    label: &str,
) {
    let app_handle = app.clone();
    let workspace_owned = workspace_id.clone();
    let label_owned = label.to_string();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Destroyed) {
            return;
        }
        handle_workspace_window_destroyed(&app_handle, &workspace_owned, &label_owned);
    });
}

// 工作区主窗关闭后的收尾：吊销令牌、终止该窗口承载的 Dock 实例；无剩余窗口与实例时自动卸载工作区。
fn handle_workspace_window_destroyed(app: &AppHandle, workspace_id: &WorkspaceId, label: &str) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let server = Arc::clone(&context.server);
    server.revoke_host_window(label);
    let terminated = server.terminate_instances_in_window(workspace_id, label);
    server.unload_workspace_if_idle(workspace_id);
    if terminated > 0 {
        server.notify_plugins_changed(workspace_id);
    }
    crate::tray::refresh_menu(app);
}

// 关闭工作区主窗；主窗关闭不等于结束工作区，实例仍由服务端状态托管。
pub fn close_workspace_window(app: &AppHandle, workspace_id: &WorkspaceId) {
    let label = workspace_label(workspace_id);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.close();
    }
}

// 统一宿主窗口配置：外链到本地服务，尺寸与标题由调用方指定。
fn build_host_window(
    app: &AppHandle,
    label: &str,
    url: &str,
    title: &str,
    width: f64,
    height: f64,
) -> anyhow::Result<WebviewWindow> {
    let parsed = url
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid window url {url}: {error}"))?;
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::External(parsed))
        .title(title)
        .inner_size(width, height)
        .browser_accelerator_keys(false)
        // 关闭 Tauri 系统拖放接管，页面内原生 HTML5 拖放（导入 zip/文件夹）才能在所有平台生效。
        .disable_drag_drop_handler()
        .build()?;
    let _ = window.set_focus();
    Ok(window)
}
