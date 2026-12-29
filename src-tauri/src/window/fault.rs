//! 插件故障处理：渲染进程崩溃提示、页面加载超时上报与故障弹窗。

use std::sync::Arc;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use cogx_core::contract::InstanceState;
use cogx_core::contract::PluginFault;
use cogx_core::contract::PluginFaultKind;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use tauri::AppHandle;
use tauri::Manager;
use tauri::webview::PageLoadEvent;

use super::WindowContext;
use super::current_language;
use super::dialog;
use super::log_failure;
use super::spawn_core_task;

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
    launch_id: u64,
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
        report_page_load_fault(&app, workspace_id, plugin_id, domain, launch_id, detail).await;
    });
}

/// 上报页面加载失败故障：排队到 Core，触发 `dialog.html` 故障窗并写日志。
///
/// 只对仍停留在 loading 阶段的实例上报：页面已完成内部 ready 握手说明插件可用，
/// 个别慢资源拖住 load 事件不算加载失败。
pub(super) async fn report_page_load_fault(
    app: &AppHandle,
    workspace_id: WorkspaceId,
    plugin_id: PluginId,
    domain: String,
    launch_id: u64,
    detail: String,
) {
    let server = match app.try_state::<WindowContext>() {
        Some(context) => Arc::clone(&context.server),
        None => return,
    };
    let log_server = Arc::clone(&server);
    let check_domain = domain.clone();
    let result = server
        .core
        .call(move |core| {
            let still_loading = core.with_tokens(|tokens| {
                tokens.lookup_by_domain(&check_domain).is_some_and(|entry| {
                    entry.launch_id() == Some(launch_id)
                        && entry.state() == Some(InstanceState::Loading)
                })
            });
            if !still_loading {
                return;
            }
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
///
/// Core 准备与窗口创建分两段异步执行，避免在主线程上阻塞等待 Core。
pub fn open_fault_dialog(app: &AppHandle, fault: PluginFault) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let kind_text = match fault.kind {
        PluginFaultKind::PageStateTimeout => "page_state_timeout",
        PluginFaultKind::PageLoadFailed => "page_load_failed",
    };
    let plugin_id = fault.plugin_id.as_str().to_string();
    let detail = fault.message.clone();
    let prepare_fault = fault.clone();
    let port = context.port;
    let core = context.server.core.clone();
    let server = Arc::clone(&context.server);
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let prepared = core
            .call(move |core| {
                if core.has_pending_fault(&prepare_fault) {
                    return None;
                }
                let fault_id = core.next_notification_id();
                let source_label =
                    core.plugin_source_label(&prepare_fault.workspace_id, &prepare_fault.plugin_id);
                core.remember_fault(fault_id.clone(), prepare_fault);
                Some((fault_id, source_label))
            })
            .await;
        let prepared = match prepared {
            Ok(value) => value,
            Err(error) => {
                crate::state::log_core_call_failure(&server, "window.fault.open", &error);
                None
            }
        };
        let Some((fault_id, source_label)) = prepared else {
            return;
        };
        let app_main = app_handle.clone();
        let _ = app_handle.run_on_main_thread(move || {
            if let Err(error) = dialog::ensure_fault_window(
                &app_main,
                port,
                &fault_id,
                kind_text,
                &plugin_id,
                &detail,
                &source_label,
            ) {
                let fault_id_owned = fault_id.clone();
                spawn_core_task(&app_main, "window.fault.open", move |core| {
                    core.forget_fault(&fault_id_owned);
                });
                log_failure(
                    &app_main,
                    "window.open_fault",
                    format!("failed to open fault dialog: {error}").as_str(),
                );
            }
        });
    });
}
