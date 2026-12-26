//! 独立场景预设窗口：创建、聚焦与销毁清理。

use cogx_core::address::preset_window_label;
use cogx_core::address::preset_window_url;
use cogx_core::contract::PresetId;
use cogx_core::contract::WorkspaceId;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindowBuilder;
use tauri::WindowEvent;

use super::WindowContext;

/// 创建或聚焦独立场景预设窗口；窗口销毁时撤销能力令牌、终止窗内插件并广播刷新。
pub(super) fn ensure_presets_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
    preset_id: &PresetId,
    title: &str,
) -> anyhow::Result<()> {
    let label = preset_window_label(workspace_id, preset_id);
    if let Some(context) = app.try_state::<WindowContext>() {
        let workspace_owned = workspace_id.clone();
        let preset_owned = preset_id.clone();
        context.server.core.call_blocking(move |core| {
            core.ensure_preset_window_token(&workspace_owned, &preset_owned)
        })??;
    }
    if let Some(window) = app.get_webview_window(&label) {
        crate::window::focus_window(&window);
        return Ok(());
    }
    let url = preset_window_url(port, workspace_id, preset_id)
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid preset window url: {error}"))?;
    let chrome = crate::platform::window::host_window_chrome();
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(format!("CogX · {title}"))
        .inner_size(1080.0, 720.0)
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
    let window = match builder.build() {
        Ok(value) => value,
        Err(error) => {
            if let Some(context) = app.try_state::<WindowContext>() {
                let workspace_owned = workspace_id.clone();
                let preset_owned = preset_id.clone();
                let label_owned = label.clone();
                if let Err(error) = context.server.core.call_blocking(move |core| {
                    core.handle_preset_window_destroyed(
                        &workspace_owned,
                        &preset_owned,
                        &label_owned,
                    );
                }) {
                    crate::state::log_core_call_failure(
                        &context.server,
                        "preset.window.destroyed",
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
    let preset_owned = preset_id.clone();
    let label_owned = label.clone();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Destroyed) {
            return;
        }
        if let Some(context) = app_handle.try_state::<WindowContext>() {
            let workspace_owned = workspace_owned.clone();
            let preset_owned = preset_owned.clone();
            let label_owned = label_owned.clone();
            if let Err(error) = context.server.core.call_blocking(move |core| {
                core.revoke_host_window(&label_owned);
                core.handle_preset_window_destroyed(&workspace_owned, &preset_owned, &label_owned);
            }) {
                crate::state::log_core_call_failure(
                    &context.server,
                    "preset.window.destroyed",
                    &error,
                );
            }
            crate::tray::refresh_menu(&app_handle);
        }
    });
    let _ = window.set_focus();
    Ok(())
}
