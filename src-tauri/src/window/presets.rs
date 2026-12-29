//! 独立分屏预设窗口：创建、聚焦、复用与销毁清理。

use cogx_core::address::preset_window_label;
use cogx_core::address::preset_window_url;
use cogx_core::contract::PresetId;
use cogx_core::contract::WorkspaceId;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewWindow;
use tauri::WindowEvent;

use super::WindowContext;

/// 创建、复用或聚焦独立分屏预设窗口；窗口销毁时按代际与令牌归属决定是否清理。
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
    let url_text = preset_window_url(port, workspace_id, preset_id);
    let url = url_text
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid preset window url {url_text}: {error}"))?;
    // 每次打开分配新代际；旧窗口的事件处理器捕获旧代际，销毁时会被忽略。
    let generation = app
        .try_state::<WindowContext>()
        .map(|context| context.next_preset_generation(&label))
        .unwrap_or(0);
    if let Some(window) = app.get_webview_window(&label) {
        if let Err(error) = window.navigate(url) {
            super::log_failure(
                app,
                "window.open_presets",
                format!("failed to navigate preset window: {error}").as_str(),
            );
        }
        attach_preset_events(app, &window, workspace_id, preset_id, &label, generation);
        crate::window::focus_window(&window);
        return Ok(());
    }
    let window = match super::build_host_window(
        app,
        super::HostWindowOptions {
            label: label.clone(),
            url: url_text,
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
                let owned = core.handle_preset_window_destroyed(
                    &workspace_owned,
                    &preset_owned,
                    &label_owned,
                );
                if owned {
                    core.revoke_host_window(&label_owned);
                }
            });
            return Err(error);
        }
    };
    attach_preset_events(app, &window, workspace_id, preset_id, &label, generation);
    Ok(())
}

// 监听独立分屏预设窗口销毁：仅当前代际的事件才通知 Core 清理，避免切换形态后旧窗误伤新实例。
fn attach_preset_events(
    app: &AppHandle,
    window: &WebviewWindow,
    workspace_id: &WorkspaceId,
    preset_id: &PresetId,
    label: &str,
    generation: u64,
) {
    let app_handle = app.clone();
    let workspace_owned = workspace_id.clone();
    let preset_owned = preset_id.clone();
    let label_owned = label.to_string();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Destroyed) {
            return;
        }
        let current = app_handle
            .try_state::<WindowContext>()
            .map(|context| context.consume_preset_generation(&label_owned, generation))
            .unwrap_or(true);
        if !current {
            return;
        }
        let workspace_task = workspace_owned.clone();
        let preset_task = preset_owned.clone();
        let label_task = label_owned.clone();
        super::spawn_core_task(&app_handle, "preset.window.destroyed", move |core| {
            // 先清理预设状态与窗内实例；仅当当前能力仍由该窗口承载时吊销窗口令牌。
            let owned =
                core.handle_preset_window_destroyed(&workspace_task, &preset_task, &label_task);
            if owned {
                core.revoke_host_window(&label_task);
            }
        });
        crate::tray::refresh_menu(&app_handle);
    });
}
