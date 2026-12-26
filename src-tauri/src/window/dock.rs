//! 独立 Dock 窗口：创建、聚焦与销毁后恢复主窗内嵌形态。

use cogx_core::address::dock_window_label;
use cogx_core::address::dock_window_url;
use cogx_core::contract::WorkspaceId;
use tauri::AppHandle;
use tauri::Manager;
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
    let window =
        match super::build_host_window(
            app,
            super::HostWindowOptions {
                label: label.clone(),
                url: dock_window_url(port, workspace_id),
                title: super::label(app, "labels.dock_window_title"),
                width: 96.0,
                height: 600.0,
                min_size: Some((72.0, 240.0)),
                placement: None,
            },
        ) {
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
                return Err(error);
            }
        };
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
    Ok(())
}
