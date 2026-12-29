//! 窗口层公共支持：焦点/关闭操作、事件日志、端口与界面语言读取。

use tauri::AppHandle;
use tauri::Manager;

use super::CONTROL_WINDOW_LABEL;
use super::WindowContext;

/// 显示、取消最小化并聚焦指定窗口；窗口已销毁等尽力而为的错误直接忽略。
pub(crate) fn focus_window(window: &tauri::WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

/// 按窗口标签关闭窗口；窗口不存在时忽略。
pub(crate) fn close_window_by_label(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.close();
    }
}

// 窗口与托盘操作失败：终端保留同样文本，同时写 JSONL 日志供日志查询页定位。
pub(crate) fn log_failure(app: &AppHandle, event: &str, detail: &str) {
    log_event(app, "error", event, "FAILED", detail);
}

// 按指定级别写窗口与托盘事件日志；上下文缺失（仅测试环境）时只输出终端。
fn log_event(app: &AppHandle, level: &str, event: &str, result: &str, detail: &str) {
    eprintln!("[cogx] {detail}");
    if let Some(context) = app.try_state::<WindowContext>() {
        context
            .server
            .logger()
            .log_system(level, None, None, event, result, Some(detail));
    }
}

// 读取窗口上下文里的服务端口；上下文缺失时返回 0（仅测试环境）。
pub(crate) fn current_port(app: &AppHandle) -> u16 {
    match app.try_state::<WindowContext>() {
        Some(context) => context.port,
        None => 0,
    }
}

/// 读取当前界面语言；窗口上下文缺失或 Core 未提供语言时回退默认语言。
pub(crate) fn current_language(app: &AppHandle) -> cogx_core::contract::UiLanguage {
    match app.try_state::<WindowContext>() {
        Some(context) => context
            .server
            .core
            .call_blocking(|core| core.current_language())
            .ok()
            .flatten()
            .unwrap_or_default(),
        None => Default::default(),
    }
}

/// 按当前语言查共享字典文案，供窗口标题等 Rust 创建的文本使用。
pub(crate) fn label(app: &AppHandle, key: &str) -> String {
    crate::i18n::text(current_language(app), key)
}

/// 按当前语言刷新 Rust 创建的窗口标题（控制中心、程序坞与三个 dialog 浮窗）。
pub fn apply_language(app: &AppHandle) {
    let language = current_language(app);
    for (label, window) in app.webview_windows() {
        let key = if label == CONTROL_WINDOW_LABEL {
            "labels.control_window_title"
        } else if cogx_core::address::is_dock_label(&label) {
            "labels.dock_window_title"
        } else if cogx_core::address::is_notify_label(&label) {
            "labels.notify_window_title"
        } else if cogx_core::address::is_confirm_label(&label) {
            "labels.confirm_window_title"
        } else if cogx_core::address::is_fault_label(&label) {
            "labels.fault_window_title"
        } else {
            continue;
        };
        let _ = window.set_title(crate::i18n::text(language, key).as_str());
    }
}
