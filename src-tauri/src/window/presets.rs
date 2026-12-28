//! 独立场景预设窗口：创建、聚焦与销毁清理。

use cogx_core::address::preset_window_label;
use cogx_core::address::preset_window_url;
use cogx_core::contract::PresetId;
use cogx_core::contract::WorkspaceId;
use tauri::AppHandle;
use tauri::Manager;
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
    let window = match super::build_host_window(
        app,
        super::HostWindowOptions {
            label: label.clone(),
            url: preset_window_url(port, workspace_id, preset_id),
            title: format!("CogX · {title}"),
            width: 1080.0,
            height: 720.0,
            min_size: Some((super::STANDALONE_WINDOW_MIN_WIDTH, 280.0)),
            placement: None,
            dock: None,
        },
    ) {
        Ok(value) => value,
        Err(error) => {
            let workspace_owned = workspace_id.clone();
            let preset_owned = preset_id.clone();
            let label_owned = label.clone();
            super::spawn_core_task(app, "preset.window.destroyed", move |core| {
                core.handle_preset_window_destroyed(&workspace_owned, &preset_owned, &label_owned);
            });
            return Err(error);
        }
    };
    let app_handle = app.clone();
    let workspace_owned = workspace_id.clone();
    let preset_owned = preset_id.clone();
    let label_owned = label.clone();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Destroyed) {
            return;
        }
        let workspace_owned = workspace_owned.clone();
        let preset_owned = preset_owned.clone();
        let label_owned = label_owned.clone();
        super::spawn_core_task(&app_handle, "preset.window.destroyed", move |core| {
            // 先清理预设状态与窗内实例，宿主窗口令牌最后吊销。
            core.handle_preset_window_destroyed(&workspace_owned, &preset_owned, &label_owned);
            core.revoke_host_window(&label_owned);
        });
        crate::tray::refresh_menu(&app_handle);
    });
    Ok(())
}
