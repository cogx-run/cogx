//! 宿主窗口层：控制中心、工作区主窗、通知/确认浮窗与 Solo 插件窗口的统一创建、关闭与状态维护。
//!
//! 窗口只在服务启动并拿到端口后创建；各窗口域与标签规则统一在核心层 `cogx_core::address`。

mod appearance;
mod dialog;
mod dock;
mod geometry;
mod host;
mod port;
mod presets;
mod solo;
mod weblet;

use std::sync::Arc;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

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

use cogx_core::contract::PluginFault;
use cogx_core::contract::PluginFaultKind;
use cogx_core::contract::PluginId;
use cogx_core::contract::PresetId;

use cogx_core::contract::WorkspaceId;
use tauri::AppHandle;
use tauri::Manager;
use tauri::webview::PageLoadEvent;

use crate::state::ServerState;
use dialog::close_auth_window;
use dialog::ensure_auth_window;
use dialog::ensure_confirm_window;
use dialog::ensure_notification_window;
use dock::ensure_dock_window;
pub use host::close_workspace_window;
pub use host::ensure_control_window;
pub use host::ensure_workspace_window;
use presets::ensure_presets_window;
use solo::SoloOpenRequest;
pub(crate) use solo::close_solo_window;
use solo::ensure_solo_window;
pub(crate) use solo::save_entry_state;

pub use cogx_core::address::{
    CONTROL_WINDOW_LABEL, confirm_window_label, control_url, dock_window_label, dock_window_url,
    fault_window_label, notification_window_label, preset_window_label, preset_window_url,
    solo_url, solo_window_label, workspace_label, workspace_url,
};
pub use cogx_core::runtime::WindowRequest;
pub use port::TauriWindowPort;

/// 窗口层共享上下文：端口、服务状态与 Solo 窗口登记表。
pub struct WindowContext {
    /// 本地服务端口。
    pub port: u16,
    /// 服务端共享状态；Solo 窗口运行态也存放在其中的内存令牌表条目里。
    pub server: Arc<ServerState>,
}

impl WindowContext {
    /// 创建窗口上下文；由 `lib.rs` 启动后托管给 Tauri。
    pub fn new(port: u16, server: Arc<ServerState>) -> Self {
        Self { port, server }
    }
}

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
        WindowRequest::CloseSolo { domain } => {
            close_solo_window(app, &domain);
            crate::tray::refresh_menu(app);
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
        WindowRequest::OpenControlSettings { .. } => {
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
                let context = app.state::<WindowContext>();
                if let Err(error) = context
                    .server
                    .core
                    .call_blocking(move |core| core.cancel_pending_confirm(&request_id))
                {
                    crate::state::log_core_call_failure(
                        &context.server,
                        "window.confirm.cancel",
                        &error,
                    );
                }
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
        WindowRequest::OpenDevTools { window_label } => {
            if let Some(window) = app.get_webview_window(&window_label) {
                #[cfg(debug_assertions)]
                window.open_devtools();
                #[cfg(not(debug_assertions))]
                {
                    let _ = &window;
                    log_event(
                        app,
                        "warn",
                        "window.devtools",
                        "UNAVAILABLE",
                        "devtools are unavailable in release builds",
                    );
                }
            }
        }
    }
}

/// 渲染进程崩溃：记录日志、尝试重载对应窗口，并用系统原生提示告知用户。
pub fn handle_renderer_crashed(app: &AppHandle, label: &str) {
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.logger().log_system(
            "error",
            None,
            None,
            "renderer.crash",
            "TERMINATED",
            Some(label),
        );
    }
    let mut detail = label.to_string();
    if let Some(window) = app.get_webview_window(label) {
        if let Err(error) = window.reload() {
            log_failure(
                app,
                "window.renderer_reload",
                format!("failed to reload crashed window {label}: {error}").as_str(),
            );
            detail = format!("{label}: {error}");
        }
    } else {
        detail = format!("{label}: window not found");
    }
    // 同一个渲染进程崩溃会连续通知多个 Webview，5 秒内只弹一次系统提示。
    static LAST_ALERT_MS: AtomicI64 = AtomicI64::new(0);
    let now = cogx_core::time::now_unix_ms();
    let last = LAST_ALERT_MS.load(Ordering::SeqCst);
    if now.saturating_sub(last) < 5_000 {
        return;
    }
    if LAST_ALERT_MS
        .compare_exchange(last, now, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let language = current_language(app);
    let title = crate::i18n::text(language, "renderer.crashedTitle");
    let message = crate::i18n::text_with(
        language,
        "renderer.crashedMessage",
        &[("detail", detail.as_str())],
    );
    let _ =
        crate::platform::prompt::show_native_alert(app, title.as_str(), message.as_str(), "error");
}

/// 处理一次页面加载事件：每次事件递增代际，`Started` 后启动超时看护；
/// 超时前没有新的加载事件且窗口仍存在时，向 Core 上报页面加载失败故障。
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_page_load_event(
    app: &AppHandle,
    token: &Arc<AtomicU64>,
    event: PageLoadEvent,
    label: &str,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    domain: &str,
    timeout_secs: u64,
) {
    let generation = token.fetch_add(1, Ordering::SeqCst) + 1;
    if event != PageLoadEvent::Started {
        return;
    }
    let app = app.clone();
    let label = label.to_string();
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let domain = domain.to_string();
    let token = Arc::clone(token);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(timeout_secs)).await;
        if token.load(Ordering::SeqCst) != generation {
            return;
        }
        if app.get_webview_window(&label).is_none() {
            return;
        }
        let seconds_text = timeout_secs.to_string();
        let detail = crate::i18n::text_with(
            current_language(&app),
            "fault.pageLoadTimeout",
            &[("seconds", seconds_text.as_str())],
        );
        report_page_load_fault(&app, workspace_id, plugin_id, domain, detail).await;
    });
}

/// 上报页面加载失败故障：排队到 Core，触发 `dialog.html` 故障窗并写日志。
pub(super) async fn report_page_load_fault(
    app: &AppHandle,
    workspace_id: cogx_core::contract::WorkspaceId,
    plugin_id: cogx_core::contract::PluginId,
    domain: String,
    detail: String,
) {
    let server = match app.try_state::<WindowContext>() {
        Some(context) => Arc::clone(&context.server),
        None => return,
    };
    let log_server = Arc::clone(&server);
    let result = server
        .core
        .call(move |core| {
            core.report_fault(
                PluginFaultKind::PageLoadFailed,
                workspace_id,
                plugin_id,
                domain,
                detail.as_str(),
            );
        })
        .await;
    if let Err(error) = result {
        crate::state::log_core_call_failure(&log_server, "window.page_load_fault", &error);
    }
}

/// 收到插件故障后弹出故障窗；同一插件同类型故障已有挂起弹窗时不再重复创建。
pub fn open_fault_dialog(app: &AppHandle, fault: PluginFault) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let kind_text = match fault.kind {
        PluginFaultKind::ReadyTimeout => "ready_timeout",
        PluginFaultKind::PageStateTimeout => "page_state_timeout",
        PluginFaultKind::PageLoadFailed => "page_load_failed",
    };
    let plugin_id = fault.plugin_id.as_str().to_string();
    let detail = fault.message.clone();
    let prepare_fault = fault.clone();
    let prepared = context
        .server
        .core
        .call_blocking(move |core| {
            if core.has_pending_fault(&prepare_fault) {
                return None;
            }
            let fault_id = core.next_notification_id();
            let source_label = format!(
                "{} · {}",
                core.workspace_display_name(&prepare_fault.workspace_id),
                prepare_fault.plugin_id.as_str()
            );
            core.remember_fault(fault_id.clone(), prepare_fault);
            Some((fault_id, source_label))
        })
        .unwrap_or(None);
    let Some((fault_id, source_label)) = prepared else {
        return;
    };
    let port = context.port;
    if let Err(error) = dialog::ensure_fault_window(
        app,
        port,
        &fault_id,
        kind_text,
        &plugin_id,
        &detail,
        &source_label,
    ) {
        if let Err(error) = context
            .server
            .core
            .call_blocking(move |core| core.forget_fault(&fault_id))
        {
            crate::state::log_core_call_failure(&context.server, "window.fault.open", &error);
        }
        log_failure(
            app,
            "window.open_fault",
            format!("failed to open fault dialog: {error}").as_str(),
        );
    }
}

// 聚焦分屏预设：独立预设窗聚焦自身，寄生在主窗的预设聚焦主窗并推送切视图事件。
fn focus_preset_window(app: &AppHandle, workspace_id: &WorkspaceId, preset_id: &PresetId) {
    let preset_label = preset_window_label(workspace_id, preset_id);
    if let Some(window) = app.get_webview_window(&preset_label) {
        crate::window::focus_window(&window);
        return;
    }
    if let Some(context) = app.try_state::<WindowContext>() {
        let workspace_owned = workspace_id.clone();
        let preset_owned = preset_id.clone();
        if let Err(error) = context.server.core.call_blocking(move |core| {
            core.notify_preset_focus(&workspace_owned, &preset_owned);
        }) {
            crate::state::log_core_call_failure(&context.server, "window.preset.focus", &error);
        }
    }
    let workspace_window = workspace_label(workspace_id);
    if let Some(window) = app.get_webview_window(&workspace_window) {
        crate::window::focus_window(&window);
    }
}

// 聚焦插件窗口：优先 Solo 小窗，否则聚焦工作区主窗；窗口不存在时不新建。
fn focus_plugin_window(app: &AppHandle, workspace_id: &WorkspaceId, domain: &str) {
    let solo_label = match app.try_state::<WindowContext>() {
        Some(context) => {
            let domain = domain.to_string();
            context
                .server
                .core
                .call_blocking(move |core| core.solo_window(&domain).map(|entry| entry.label))
                .unwrap_or(None)
        }
        None => None,
    };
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

// 窗口与托盘操作失败：终端保留同样文本，同时写 JSONL 日志供日志查询页定位。
pub(crate) fn log_failure(app: &AppHandle, event: &str, detail: &str) {
    log_event(app, "error", event, "FAILED", detail);
}

// 按指定级别写窗口与托盘事件日志；上下文缺失（仅测试环境）时只输出终端。
pub(crate) fn log_event(app: &AppHandle, level: &str, event: &str, result: &str, detail: &str) {
    eprintln!("[cogx] {detail}");
    if let Some(context) = app.try_state::<WindowContext>() {
        context
            .server
            .logger()
            .log_system(level, None, None, event, result, Some(detail));
    }
}

// 读取窗口上下文里的服务端口；上下文缺失时返回 0（仅测试环境）。
fn current_port(app: &AppHandle) -> u16 {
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
