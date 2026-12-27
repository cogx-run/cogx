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
        titlebar: entry.titlebar,
        transparent: entry.transparent,
    })
}

/// 把持久化的外观实时应用到 Solo/Weblet 窗口。
///
/// 窗口登记由 Core 直接传入，窗口层不回调 Core，避免在 Core 线程上重入；
/// 单项窗口调用失败只记日志，不影响已落盘状态。
pub(crate) fn apply_solo_appearance(
    app: &AppHandle,
    runtime: &SoloWindowRuntime,
    state: &SoloWindowState,
) {
    let Some(window) = app.get_webview_window(&runtime.label) else {
        return;
    };
    // Weblet 不参与鼠标穿透；置顶与其余外观照常生效。
    let click_through = if runtime.is_weblet {
        false
    } else {
        state.click_through
    };
    if let Err(error) = window.set_always_on_top(state.always_on_top) {
        log_apply_failure(app, runtime, "always_on_top", &error);
    }
    if let Err(error) = window.set_ignore_cursor_events(click_through) {
        log_apply_failure(app, runtime, "click_through", &error);
    }
    if let Err(error) = window.set_decorations(state.titlebar) {
        log_apply_failure(app, runtime, "titlebar", &error);
    }
    if let Err(error) =
        window.set_background_color(Some(appearance::background_color(state.transparent)))
    {
        log_apply_failure(app, runtime, "transparent", &error);
    }
}

// 外观单项应用失败：写系统日志，便于定位平台差异或窗口已销毁。
fn log_apply_failure(
    app: &AppHandle,
    runtime: &SoloWindowRuntime,
    field: &str,
    error: &tauri::Error,
) {
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.logger().log_system(
            "warn",
            Some(&runtime.workspace_id),
            Some(&runtime.plugin_id),
            "window.solo",
            "APPLY_FAILED",
            Some(format!("{field}: {error}").as_str()),
        );
    }
}
