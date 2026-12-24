//! Solo/Weblet 窗口状态：几何读取、状态落盘与外观实时应用。

use cogx_core::contract::SoloWindowState;
use cogx_core::identity::SoloWindowRuntime;
use cogx_core::window_state::save_solo_state;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewWindow;

use super::super::WindowContext;
use super::super::appearance;

/// 把当前窗口几何与登记标记写回 `.cogx/state/<plugin_id>.json`，失败只记录到终端。
pub(crate) fn save_entry_state(app: &AppHandle, domain: &str) -> bool {
    let entry = {
        let context = app.state::<WindowContext>();
        let domain = domain.to_string();
        match context
            .server
            .core
            .call_blocking(move |core| core.solo_window(&domain))
            .unwrap_or(None)
        {
            Some(value) => value,
            None => return false,
        }
    };
    let Some(window) = app.get_webview_window(&entry.label) else {
        return false;
    };
    let Some(state) = window_state(&window, &entry) else {
        return false;
    };
    match save_solo_state(&entry.workspace_root, &entry.plugin_id, &state) {
        Ok(()) => true,
        Err(error) => {
            let message = error.to_string();
            app.state::<WindowContext>().server.logger().log_system(
                "warn",
                Some(&entry.workspace_id),
                Some(&entry.plugin_id),
                "window.solo",
                "SAVE_FAILED",
                Some(message.as_str()),
            );
            false
        }
    }
}

// 从真实窗口读取几何并合入登记标记；读取失败返回 None。
pub(super) fn window_state(
    window: &WebviewWindow,
    entry: &SoloWindowRuntime,
) -> Option<SoloWindowState> {
    let scale = window.scale_factor().ok()?;
    let position = window.outer_position().ok()?;
    let size = window.inner_size().ok()?;
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    Some(SoloWindowState {
        x: f64::from(position.x) / scale,
        y: f64::from(position.y) / scale,
        width: f64::from(size.width) / scale,
        height: f64::from(size.height) / scale,
        always_on_top: entry.always_on_top,
        click_through: entry.click_through,
        frame: entry.frame,
        opacity: entry.opacity,
        background_color: entry.background_color.clone(),
    })
}

/// 把持久化的外观实时应用到 Solo/Weblet 窗口，并同步窗口登记表。
///
/// 仅做尽力而为的窗口调用：窗口已销毁或平台不支持某项设置时只跳过，不影响已落盘状态。
pub(crate) fn apply_solo_appearance(app: &AppHandle, domain: &str, state: &SoloWindowState) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let runtimes = {
        let domain = domain.to_string();
        context
            .server
            .core
            .call_blocking(move |core| core.solo_window(&domain))
            .unwrap_or(None)
    };
    let Some(runtime_is_weblet) = runtimes.as_ref().map(|entry| entry.is_weblet) else {
        return;
    };
    // Weblet 不参与鼠标穿透；置顶与其余外观照常生效。
    let click_through = if runtime_is_weblet {
        false
    } else {
        state.click_through
    };
    let state_owned = state.clone();
    let snapshot = {
        let domain = domain.to_string();
        context
            .server
            .core
            .call_blocking(move |core| {
                core.update_solo_window(&domain, |entry| {
                    entry.always_on_top = state_owned.always_on_top;
                    entry.click_through = click_through;
                    entry.frame = if runtime_is_weblet {
                        true
                    } else {
                        state_owned.frame
                    };
                    entry.opacity = state_owned.opacity;
                    entry.background_color = state_owned.background_color.clone();
                    (
                        entry.label.clone(),
                        entry.is_weblet,
                        entry.transparent_default,
                    )
                })
            })
            .unwrap_or(None)
    };
    let Some((label, is_weblet, transparent_default)) = snapshot else {
        return;
    };
    let Some(window) = app.get_webview_window(&label) else {
        return;
    };
    let _ = window.set_always_on_top(state.always_on_top);
    let _ = window.set_ignore_cursor_events(click_through);
    if !is_weblet {
        let _ = window.set_decorations(state.frame);
    }
    let background = appearance::background_color(
        state.opacity,
        state.background_color.as_deref(),
        transparent_default,
    );
    let _ = window.set_background_color(Some(background));
}

/// 读取 Solo/Weblet 窗口的实时状态（几何来自窗口，外观来自登记条目）。
pub(crate) fn live_solo_state(
    app_handle: Option<&AppHandle>,
    domain: &str,
) -> Option<SoloWindowState> {
    let app = app_handle?;
    let context = app.try_state::<WindowContext>()?;
    let domain = domain.to_string();
    let entry = context
        .server
        .core
        .call_blocking(move |core| core.solo_window(&domain))
        .unwrap_or(None)?;
    let window = app.get_webview_window(&entry.label)?;
    window_state(&window, &entry)
}

/// 查询 Solo 窗口开发者工具开关登记；窗口层缺失或未登记返回 false。
pub(crate) fn is_solo_devtools_open(app_handle: Option<&AppHandle>, domain: &str) -> bool {
    let Some(app) = app_handle else {
        return false;
    };
    let Some(context) = app.try_state::<WindowContext>() else {
        return false;
    };
    let domain = domain.to_string();
    context
        .server
        .core
        .call_blocking(move |core| core.solo_window(&domain))
        .unwrap_or(None)
        .map(|entry| entry.devtools_open)
        .unwrap_or(false)
}
