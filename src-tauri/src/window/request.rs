//! 窗口请求路由：把 Core 发出的 `WindowRequest` 分发到对应窗口与托盘操作。

use cogx_core::address::confirm_window_label;
use cogx_core::address::dock_window_label;
use cogx_core::address::fault_window_label;
use cogx_core::address::notification_window_label;
use cogx_core::address::preset_window_label;
use cogx_core::address::workspace_label;
use cogx_core::contract::PresetId;
use cogx_core::contract::WorkspaceId;
use cogx_core::runtime::WindowRequest;
use tauri::AppHandle;
use tauri::Manager;

use super::WindowContext;
use super::close_window_by_label;
use super::current_port;
use super::dialog::close_auth_window;
use super::dialog::ensure_auth_window;
use super::dialog::ensure_confirm_window;
use super::dialog::ensure_notification_window;
use super::dock::ensure_dock_window;
use super::host::close_workspace_window;
use super::host::ensure_control_window;
use super::host::ensure_workspace_window;
use super::log_failure;
use super::presets::ensure_presets_window;
use super::solo::SoloOpenRequest;
use super::solo::close_solo_window;
use super::solo::ensure_solo_window;

/// 按请求执行窗口操作；创建失败只记录终端错误，不中断服务。
pub fn handle_window_request(app: &AppHandle, request: WindowRequest) {
    match request {
        WindowRequest::OpenWorkspace { workspace_id, name } => {
            let port = current_port(app);
            if let Err(error) = ensure_workspace_window(app, port, &workspace_id, &name) {
                log_failure(
                    app,
                    "window.open_workspace",
                    format!("failed to open workspace window: {error}").as_str(),
                );
            }
            crate::tray::refresh_menu(app);
        }
        WindowRequest::CloseWorkspace { workspace_id } => {
            close_workspace_window(app, &workspace_id);
            crate::tray::refresh_menu(app);
        }
        WindowRequest::OpenSolo {
            workspace_id,
            plugin_id,
            plugin_name: _,
            domain,
            title,
            workspace_root,
            solo,
            weblet,
            launch_id,
        } => {
            let port = current_port(app);
            let open = SoloOpenRequest {
                workspace_id,
                plugin_id,
                domain,
                title,
                workspace_root,
                solo,
                weblet,
                launch_id,
            };
            if let Err(error) = ensure_solo_window(app, port, open) {
                log_failure(
                    app,
                    "window.open_solo",
                    format!("failed to open solo window: {error}").as_str(),
                );
            }
            crate::tray::refresh_menu(app);
        }
        WindowRequest::CloseSolo {
            domain,
            window_label,
        } => {
            close_solo_window(app, &domain, &window_label);
            crate::tray::refresh_menu(app);
        }
        WindowRequest::CenterSolo { window } => {
            if let Err(error) = super::solo::center_solo_window(app, &window) {
                log_failure(
                    app,
                    "window.center_solo",
                    format!("failed to center solo window: {error}").as_str(),
                );
            }
            let workspace_id = window.workspace_id.clone();
            super::spawn_core_task(app, "window.center_solo", move |core| {
                core.notify_plugins_changed(&workspace_id);
            });
        }
        WindowRequest::OpenPresets {
            workspace_id,
            preset_id,
            title,
        } => {
            let port = current_port(app);
            if let Err(error) = ensure_presets_window(app, port, &workspace_id, &preset_id, &title)
            {
                log_failure(
                    app,
                    "window.open_presets",
                    format!("failed to open preset window: {error}").as_str(),
                );
            }
            crate::tray::refresh_menu(app);
        }
        WindowRequest::ClosePresets {
            workspace_id,
            preset_id,
        } => {
            let label = preset_window_label(&workspace_id, &preset_id);
            close_window_by_label(app, &label);
        }
        WindowRequest::OpenDetail {
            workspace_id,
            kind,
            target_id,
            title,
        } => {
            let port = current_port(app);
            if let Err(error) = super::detail::ensure_detail_window(
                app,
                port,
                &workspace_id,
                kind,
                &target_id,
                &title,
            ) {
                log_failure(
                    app,
                    "window.open_detail",
                    format!("failed to open detail window: {error}").as_str(),
                );
            }
            crate::tray::refresh_menu(app);
        }
        WindowRequest::OpenFilePreview {
            workspace_id,
            path,
            title,
        } => {
            let port = current_port(app);
            if let Err(error) = super::file_preview::ensure_file_preview_window(
                app,
                port,
                &workspace_id,
                &path,
                &title,
            ) {
                log_failure(
                    app,
                    "window.open_file_preview",
                    format!("failed to open file preview window: {error}").as_str(),
                );
            }
            crate::tray::refresh_menu(app);
        }
        WindowRequest::OpenDock { workspace_id } => {
            let port = current_port(app);
            if let Err(error) = ensure_dock_window(app, port, &workspace_id) {
                log_failure(
                    app,
                    "window.open_dock",
                    format!("failed to open dock window: {error}").as_str(),
                );
            }
            crate::tray::refresh_menu(app);
        }
        WindowRequest::CloseDock { workspace_id } => {
            let label = dock_window_label(&workspace_id);
            close_window_by_label(app, &label);
        }
        WindowRequest::ApplyDockAppearance {
            workspace_id,
            titlebar,
            transparent,
        } => {
            super::dock::apply_dock_window_appearance(app, &workspace_id, titlebar, transparent);
        }
        WindowRequest::FocusPreset {
            workspace_id,
            preset_id,
        } => {
            focus_preset_window(app, &workspace_id, &preset_id);
        }
        WindowRequest::OpenExternalUrl { url } => {
            if let Err(error) = crate::platform::opener::open_external_url(Some(app), &url) {
                log_failure(
                    app,
                    "window.open_external_url",
                    format!("failed to open external url: {error}").as_str(),
                );
            }
        }
        WindowRequest::OpenControl => {
            let port = current_port(app);
            if let Err(error) = ensure_control_window(app, port) {
                log_failure(
                    app,
                    "window.open_control",
                    format!("failed to open control window: {error}").as_str(),
                );
            }
        }
        WindowRequest::StartDragging { window_label } => {
            if let Some(window) = app.get_webview_window(&window_label) {
                let _ = window.start_dragging();
            }
        }
        WindowRequest::OpenNotification {
            notification_id,
            workspace_id,
            plugin_id,
            title,
            body,
            source_label,
            host_kind,
        } => {
            let port = current_port(app);
            if let Err(error) = ensure_notification_window(
                app,
                port,
                &notification_id,
                &workspace_id,
                &plugin_id,
                &title,
                &body,
                &source_label,
                host_kind.as_deref(),
            ) {
                log_failure(
                    app,
                    "window.open_notification",
                    format!("failed to open notification window: {error}").as_str(),
                );
            }
        }
        WindowRequest::CloseNotification { notification_id } => {
            let label = notification_window_label(&notification_id);
            close_window_by_label(app, &label);
        }
        WindowRequest::OpenConfirm {
            request_id,
            workspace_id: _,
            plugin_id: _,
            title,
            message,
            confirm_text,
            cancel_text,
            source_label,
            host_kind,
        } => {
            let port = current_port(app);
            if let Err(error) = ensure_confirm_window(
                app,
                port,
                &request_id,
                &title,
                &message,
                &confirm_text,
                &cancel_text,
                &source_label,
                host_kind.as_deref(),
            ) {
                log_failure(
                    app,
                    "window.open_confirm",
                    format!("failed to open confirm window: {error}").as_str(),
                );
                // 窗口创建失败时按取消处理，避免插件请求永久挂起。
                super::spawn_core_task(app, "window.confirm.cancel", move |core| {
                    core.cancel_pending_confirm(&request_id);
                });
            }
        }
        WindowRequest::CloseConfirm { request_id } => {
            let label = confirm_window_label(&request_id);
            close_window_by_label(app, &label);
        }
        WindowRequest::CloseFaultDialog { fault_id } => {
            let label = fault_window_label(&fault_id);
            close_window_by_label(app, &label);
        }
        WindowRequest::FocusPlugin {
            workspace_id,
            plugin_id: _,
            domain,
        } => {
            focus_plugin_window(app, &workspace_id, &domain);
        }
        WindowRequest::OpenAuthPrompt {
            workspace_id,
            plugin_id,
        } => {
            let port = current_port(app);
            if let Err(error) = ensure_auth_window(app, port, &workspace_id, &plugin_id) {
                log_failure(
                    app,
                    "window.open_auth",
                    format!("failed to open auth dialog: {error}").as_str(),
                );
            }
        }
        WindowRequest::CloseAuthDialog { window_label } => {
            close_auth_window(app, &window_label);
        }
        WindowRequest::OpenQuotaWarning {
            workspace_id,
            plugin_id,
            used_bytes,
            quota_bytes,
        } => {
            let port = current_port(app);
            if let Err(error) = super::dialog::ensure_quota_window(
                app,
                port,
                &workspace_id,
                &plugin_id,
                used_bytes,
                quota_bytes,
            ) {
                log_failure(
                    app,
                    "window.open_quota_warning",
                    format!("failed to open quota warning dialog: {error}").as_str(),
                );
            }
        }
        WindowRequest::OpenDevTools { window_label } => {
            if let Some(window) = app.get_webview_window(&window_label) {
                window.open_devtools();
            }
        }
        WindowRequest::OpenWallpaper {
            workspace_id,
            display_id,
            title,
            target,
        } => {
            let request = super::wallpaper::WallpaperOpenRequest {
                workspace_id,
                display_id,
                title,
                target,
            };
            super::wallpaper::ensure_wallpaper_window(app, request);
        }
        WindowRequest::CloseWallpaper { window_label } => {
            super::wallpaper::close_wallpaper_window(app, &window_label);
        }
        WindowRequest::SyncShortcuts => {
            crate::shortcut::sync_global_shortcuts(app);
            if let Some(context) = app.try_state::<WindowContext>() {
                crate::shortcut::broadcast_shortcut_changed(&context.server);
            }
        }
        WindowRequest::CloseHostWindow { window_label } => {
            close_window_by_label(app, &window_label);
        }
    }
}

// 聚焦分屏预设：独立预设窗聚焦自身，寄生在主窗的预设聚焦主窗并推送切视图事件。
fn focus_preset_window(app: &AppHandle, workspace_id: &WorkspaceId, preset_id: &PresetId) {
    let preset_label = preset_window_label(workspace_id, preset_id);
    if let Some(window) = app.get_webview_window(&preset_label) {
        crate::window::focus_window(&window);
        return;
    }
    let workspace_owned = workspace_id.clone();
    let preset_owned = preset_id.clone();
    super::spawn_core_task(app, "window.preset.focus", move |core| {
        core.notify_preset_focus(&workspace_owned, &preset_owned);
    });
    let workspace_window = workspace_label(workspace_id);
    if let Some(window) = app.get_webview_window(&workspace_window) {
        crate::window::focus_window(&window);
    }
}

// 聚焦插件窗口：优先 Solo 小窗，否则聚焦工作区主窗；窗口不存在时不新建。
fn focus_plugin_window(app: &AppHandle, workspace_id: &WorkspaceId, domain: &str) {
    let solo_label = app
        .try_state::<WindowContext>()
        .and_then(|context| context.solo_windows().label_for_domain(domain));
    if let Some(label) = solo_label
        && let Some(window) = app.get_webview_window(&label)
    {
        crate::window::focus_window(&window);
        return;
    }
    let label = workspace_label(workspace_id);
    if let Some(window) = app.get_webview_window(&label) {
        crate::window::focus_window(&window);
    }
}
