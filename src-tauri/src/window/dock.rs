//! 独立 Dock 窗口：创建、聚焦与销毁后恢复主窗内嵌形态。

use cogx_core::address::dock_window_label;
use cogx_core::address::dock_window_url;
use cogx_core::contract::WorkspaceId;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindowBuilder;
use tauri::WindowEvent;

use super::WindowContext;

/// 创建或聚焦独立程序坞窗口；销毁时恢复主窗内嵌形态并写回配置。
pub(super) fn ensure_dock_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
) -> anyhow::Result<()> {
    let label = dock_window_label(workspace_id);
    if let Some(context) = app.try_state::<WindowContext>() {
        let workspace_owned = workspace_id.clone();
        context
            .server
            .core
            .call_blocking(move |core| core.ensure_dock_window_token(&workspace_owned))??;
    }
    if let Some(window) = app.get_webview_window(&label) {
        crate::window::focus_window(&window);
        return Ok(());
    }
    let url = dock_window_url(port, workspace_id)
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid dock window url: {error}"))?;
    let dock_title = super::label(app, "labels.dock_window_title");
    let chrome = crate::platform::window::host_window_chrome();
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(dock_title)
        .inner_size(96.0, 600.0)
        .min_inner_size(72.0, 240.0)
        .decorations(chrome.decorations)
        .transparent(chrome.transparent)
        .background_color(chrome.background)
        .browser_accelerator_keys(false)
        .zoom_hotkeys_enabled(false)
        .disable_drag_drop_handler()
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler();
    #[cfg(target_os = "macos")]
    {
        if chrome.overlay_titlebar {
            builder = builder
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true);
        }
    }
    if let Some(shadow) = chrome.shadow {
        builder = builder.shadow(shadow);
    }
    let window =
        match builder.build() {
            Ok(value) => value,
            Err(error) => {
                if let Some(context) = app.try_state::<WindowContext>() {
                    let workspace_owned = workspace_id.clone();
                    if let Err(error) = context.server.core.call_blocking(move |core| {
                        core.handle_dock_window_destroyed(&workspace_owned)
                    }) {
                        crate::state::log_core_call_failure(
                            &context.server,
                            "dock.window.destroyed",
                            &error,
                        );
                    }
                }
                return Err(error.into());
            }
        };
    crate::platform::window::apply_host_window_corners(&window);
    let app_handle = app.clone();
    let workspace_owned = workspace_id.clone();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Destroyed) {
            return;
        }
        if let Some(context) = app_handle.try_state::<WindowContext>() {
            let workspace_owned = workspace_owned.clone();
            if let Err(error) = context
                .server
                .core
                .call_blocking(move |core| core.handle_dock_window_destroyed(&workspace_owned))
            {
                crate::state::log_core_call_failure(
                    &context.server,
                    "dock.window.destroyed",
                    &error,
                );
            }
            crate::tray::refresh_menu(&app_handle);
        }
    });
    let _ = window.set_focus();
    Ok(())
}
