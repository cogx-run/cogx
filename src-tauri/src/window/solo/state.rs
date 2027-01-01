//! Solo/Weblet 窗口状态：几何读取、缓存刷新、防抖落盘与外观实时应用。

use cogx_core::contract::SoloWindowState;
use cogx_core::identity::SoloWindowRuntime;
use cogx_core::runtime::CoreHandle;
use cogx_core::window_state::save_solo_state;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewWindow;

use super::super::WindowContext;
use super::super::appearance;
use super::cache::CachedSoloWindow;

/// 窗口移动/缩放后的落盘防抖间隔（毫秒）。
pub(super) const SOLO_STATE_SAVE_DEBOUNCE_MS: u64 = 300;

// 从真实窗口读取几何并合入登记外观标记；读取失败返回 None。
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
        show_in_taskbar: entry.show_in_taskbar,
    })
}

// 把指定状态写入磁盘并标记缓存干净；失败只记系统日志。
//
// 状态文件只由 Core 线程落盘：已在 Core 线程时直接写，其余线程排队到 Core 线程执行。
pub(super) fn persist_state(
    app: &AppHandle,
    runtime: &SoloWindowRuntime,
    state: &SoloWindowState,
) -> bool {
    let Some(context) = app.try_state::<WindowContext>() else {
        return false;
    };
    match write_solo_state(&context.server.core, runtime, state) {
        Ok(()) => {
            context.solo_windows().mark_clean(&runtime.domain);
            true
        }
        Err(error) => {
            let message = error.to_string();
            context.server.logger().log_system(
                "warn",
                Some(&runtime.workspace_id),
                Some(&runtime.plugin_id),
                "window.solo",
                "SAVE_FAILED",
                Some(message.as_str()),
            );
            false
        }
    }
}

// 在 Core 单写者线程执行状态落盘；非 Core 线程通过 Core 队列排队，避免两个线程同时写同一文件。
fn write_solo_state(
    core: &CoreHandle,
    runtime: &SoloWindowRuntime,
    state: &SoloWindowState,
) -> anyhow::Result<()> {
    if core.is_actor_thread() {
        return save_solo_state(&runtime.workspace_root, &runtime.plugin_id, state);
    }
    let workspace_root = runtime.workspace_root.clone();
    let plugin_id = runtime.plugin_id.clone();
    let state = state.clone();
    core.call_blocking(move |_core| save_solo_state(&workspace_root, &plugin_id, &state))
        .map_err(|error| anyhow::anyhow!("core actor is unavailable: {error}"))?
}

/// 把缓存中的最新状态落盘；Core 删除令牌前与窗口关闭收尾调用。
///
/// 只读写窗口层缓存与状态文件，不回调 Core，可在 Core 线程安全执行。
pub(crate) fn persist_solo_state(app: &AppHandle, runtime: &SoloWindowRuntime) -> bool {
    let Some(context) = app.try_state::<WindowContext>() else {
        return false;
    };
    let Some(cached) = context.solo_windows().get(&runtime.domain) else {
        return false;
    };
    persist_state(app, &cached.runtime, &cached.state)
}

// 从真实窗口刷新缓存并立即落盘；窗口关闭与显式保存调用。
pub(crate) fn save_entry_state(app: &AppHandle, domain: &str) -> bool {
    let Some(context) = app.try_state::<WindowContext>() else {
        return false;
    };
    let Some(cached) = context.solo_windows().get(domain) else {
        return false;
    };
    let state = match app.get_webview_window(&cached.runtime.label) {
        Some(window) => match window_state(&window, &cached.runtime) {
            Some(value) => value,
            None => cached.state.clone(),
        },
        None => cached.state.clone(),
    };
    context
        .solo_windows()
        .update_state(domain, state.clone(), true);
    persist_state(app, &cached.runtime, &state)
}

// 只从窗口读取几何更新内存缓存（不落盘），移动/缩放事件立即同步用。
pub(super) fn refresh_cached_state(app: &AppHandle, domain: &str) -> bool {
    let Some(context) = app.try_state::<WindowContext>() else {
        return false;
    };
    let Some(cached) = context.solo_windows().get(domain) else {
        return false;
    };
    let Some(window) = app.get_webview_window(&cached.runtime.label) else {
        return false;
    };
    let Some(state) = window_state(&window, &cached.runtime) else {
        return false;
    };
    context.solo_windows().update_state(domain, state, true);
    true
}

// 在阻塞线程把缓存快照写入磁盘；由防抖任务调用。
pub(super) fn persist_cached_blocking(app: &AppHandle, cached: &CachedSoloWindow) -> bool {
    persist_state(app, &cached.runtime, &cached.state)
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
    if let Some(context) = app.try_state::<WindowContext>() {
        context.solo_windows().update_appearance(runtime, state);
    }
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
    if let Err(error) = window.set_skip_taskbar(!state.show_in_taskbar) {
        log_apply_failure(app, runtime, "show_in_taskbar", &error);
    }
    // Weblet 强制保留系统标题栏且不透明，其余 Solo 窗口按保存的外观切换。
    let (titlebar, transparent) = if runtime.is_weblet {
        (true, false)
    } else {
        (state.titlebar, state.transparent)
    };
    if let Err(error) = window.set_decorations(titlebar) {
        log_apply_failure(app, runtime, "titlebar", &error);
    }
    if let Err(error) = window.set_background_color(Some(appearance::background_color(transparent)))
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
