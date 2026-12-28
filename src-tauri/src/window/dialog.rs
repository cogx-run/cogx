//! 通知卡窗、确认浮窗、故障弹窗与授权提示窗：统一弹窗外观、令牌登记与销毁清理。

use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::HOST_DOMAIN;
use cogx_core::identity::WindowKind;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindowBuilder;
use tauri::WindowEvent;

use super::WindowContext;

/// 自绘标题栏高度（逻辑像素），窗口高度在内容区基础上追加该值。
const DIALOG_TITLEBAR_HEIGHT: f64 = 36.0;

/// 弹窗销毁时需要一并清理的挂起状态。
#[derive(Clone)]
enum DialogCleanup {
    Notify(String),
    Confirm(String),
    Fault(String),
    Auth,
    Quota,
}

impl DialogCleanup {
    /// 销毁回调写入的日志事件名。
    fn close_event(&self) -> &'static str {
        match self {
            Self::Notify(_) => "dialog.notify.close",
            Self::Confirm(_) => "dialog.confirm.close",
            Self::Fault(_) => "dialog.fault.close",
            Self::Auth => "dialog.auth.close",
            Self::Quota => "dialog.quota.close",
        }
    }
}

// 读取弹窗标题使用的工作区名与插件标题；上下文缺失时退回标识文本。
fn dialog_subject_labels(
    app: &AppHandle,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> (String, String) {
    if let Some(context) = app.try_state::<WindowContext>() {
        let workspace_owned = workspace_id.clone();
        let plugin_owned = plugin_id.clone();
        if let Ok((workspace_name, plugin_title)) = context.server.core.call_blocking(move |core| {
            (
                core.workspace_display_name(&workspace_owned),
                core.plugin_display_title(&workspace_owned, &plugin_owned),
            )
        }) {
            return (workspace_name, plugin_title);
        }
    }
    (
        workspace_id.as_str().to_string(),
        plugin_id.as_str().to_string(),
    )
}

/// 弹窗窗口构建参数：统一弹窗外观，按窗口类型指定尺寸、定位、焦点与销毁清理。
struct DialogWindowOptions {
    label: String,
    kind: WindowKind,
    workspace_id: Option<WorkspaceId>,
    subject: String,
    title: String,
    url: tauri::Url,
    width: f64,
    height: f64,
    position: Option<(f64, f64)>,
    focus: bool,
    skip_taskbar: bool,
    cleanup: DialogCleanup,
}

// 组装带查询参数的弹窗页面地址；参数统一交给 URL 库编码。
fn build_page_url(port: u16, pairs: &[(&str, &str)]) -> anyhow::Result<tauri::Url> {
    let mut url = format!("http://{HOST_DOMAIN}:{port}/dialog.html")
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid host page url: {error}"))?;
    {
        let mut query = url.query_pairs_mut();
        for (key, value) in pairs {
            query.append_pair(key, value);
        }
    }
    Ok(url)
}

// 为弹窗登记宿主窗口令牌。
fn ensure_dialog_token(app: &AppHandle, options: &DialogWindowOptions) -> anyhow::Result<()> {
    if let Some(context) = app.try_state::<WindowContext>() {
        let label = options.label.clone();
        let kind = options.kind;
        let workspace_id = options.workspace_id.clone();
        let subject = Some(options.subject.clone());
        context.server.core.call_blocking(move |core| {
            core.ensure_host_window_token(&label, kind, workspace_id, subject)
        })??;
    }
    Ok(())
}

// 弹窗创建失败时异步回收刚签发的令牌。
fn revoke_dialog_token(app: &AppHandle, label: &str) {
    let label_owned = label.to_string();
    super::spawn_core_task(app, "dialog.window.cleanup", move |core| {
        core.revoke_host_window(&label_owned);
    });
}

// 打开弹窗：登记令牌、复用已有窗口或按统一外观创建新窗口，并挂上销毁清理。
fn open_dialog_window(app: &AppHandle, options: DialogWindowOptions) -> anyhow::Result<()> {
    ensure_dialog_token(app, &options)?;
    if let Some(existing) = app.get_webview_window(&options.label) {
        if options.focus {
            crate::window::focus_window(&existing);
        }
        return Ok(());
    }
    let chrome = crate::platform::window::dialog_window_chrome();
    let mut builder = WebviewWindowBuilder::new(
        app,
        options.label.as_str(),
        WebviewUrl::External(options.url.clone()),
    )
    .title(options.title.clone())
    .inner_size(options.width, options.height)
    .resizable(false)
    .decorations(chrome.decorations)
    .transparent(chrome.transparent)
    .background_color(chrome.background)
    .browser_accelerator_keys(false)
    .zoom_hotkeys_enabled(false)
    .disable_drag_drop_handler()
    .always_on_top(true)
    .focused(options.focus)
    .skip_taskbar(options.skip_taskbar);
    if let Some((x, y)) = options.position {
        builder = builder.position(x, y);
    } else {
        builder = builder.center();
    }
    if let Some(shadow) = chrome.shadow {
        builder = builder.shadow(shadow);
    }
    let window = match builder.build() {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免遗留无主窗口令牌。
            revoke_dialog_token(app, &options.label);
            return Err(error.into());
        }
    };
    crate::platform::window::apply_host_window_corners(&window);
    let app_handle = app.clone();
    let label = options.label.clone();
    let cleanup = options.cleanup.clone();
    let close_event = cleanup.close_event();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Destroyed) {
            return;
        }
        let label_inner = label.clone();
        let cleanup_inner = cleanup.clone();
        super::spawn_core_task(&app_handle, close_event, move |core| {
            // 先清理挂起状态，宿主窗口令牌最后吊销。
            match &cleanup_inner {
                DialogCleanup::Notify(id) => core.forget_notification(id),
                DialogCleanup::Confirm(id) => core.cancel_pending_confirm(id),
                DialogCleanup::Fault(id) => core.forget_fault(id),
                DialogCleanup::Auth | DialogCleanup::Quota => {}
            }
            core.revoke_host_window(&label_inner);
        });
    });
    if options.focus {
        let _ = window.set_focus();
    } else {
        let _ = window.show();
    }
    Ok(())
}

/// 在宿主窗口中创建一张通知卡：无边框、置顶、不抢焦点并叠在右下角；归属控制中心 dialog 子域。
#[allow(clippy::too_many_arguments)]
pub(super) fn ensure_notification_window(
    app: &AppHandle,
    port: u16,
    notification_id: &str,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    title: &str,
    body: &str,
    source_label: &str,
    host_kind: Option<&str>,
) -> anyhow::Result<()> {
    let label = super::notification_window_label(notification_id);
    let mut pairs: Vec<(&str, &str)> = vec![
        ("type", "notify"),
        ("window_label", label.as_str()),
        ("id", notification_id),
        ("workspace_id", workspace_id.as_str()),
        ("plugin_id", plugin_id.as_str()),
        ("title", title),
        ("body", body),
        ("source", source_label),
    ];
    if let Some(kind) = host_kind {
        pairs.push(("host_kind", kind));
    }
    let (x, y) = next_notification_position(app);
    let url = build_page_url(port, &pairs)?;
    open_dialog_window(
        app,
        DialogWindowOptions {
            label,
            kind: WindowKind::DialogNotify,
            workspace_id: None,
            subject: notification_id.to_string(),
            title: super::label(app, "labels.notify_window_title"),
            url,
            width: 340.0,
            height: 96.0 + DIALOG_TITLEBAR_HEIGHT,
            position: Some((x, y)),
            focus: false,
            skip_taskbar: true,
            cleanup: DialogCleanup::Notify(notification_id.to_string()),
        },
    )
}

/// 创建确认浮窗：居中置顶，归属控制中心 dialog 子域；窗口销毁时吊销令牌并把挂起请求按取消处理。
#[allow(clippy::too_many_arguments)]
pub(super) fn ensure_confirm_window(
    app: &AppHandle,
    port: u16,
    request_id: &str,
    title: &str,
    message: &str,
    confirm_text: &str,
    cancel_text: &str,
    source_label: &str,
    host_kind: Option<&str>,
) -> anyhow::Result<()> {
    let label = super::confirm_window_label(request_id);
    let mut pairs: Vec<(&str, &str)> = vec![
        ("type", "confirm"),
        ("window_label", label.as_str()),
        ("request_id", request_id),
        ("title", title),
        ("message", message),
        ("confirm_text", confirm_text),
        ("cancel_text", cancel_text),
        ("source", source_label),
    ];
    if let Some(kind) = host_kind {
        pairs.push(("host_kind", kind));
    }
    let url = build_page_url(port, &pairs)?;
    open_dialog_window(
        app,
        DialogWindowOptions {
            label,
            kind: WindowKind::DialogConfirm,
            workspace_id: None,
            subject: request_id.to_string(),
            title: super::label(app, "labels.confirm_window_title"),
            url,
            width: 440.0,
            height: 240.0 + DIALOG_TITLEBAR_HEIGHT,
            position: None,
            focus: true,
            skip_taskbar: false,
            cleanup: DialogCleanup::Confirm(request_id.to_string()),
        },
    )
}

/// 创建故障弹窗：文案由前端按 language 字典生成，这里只传故障类型、插件标识与原始诊断信息。
#[allow(clippy::too_many_arguments)]
pub(super) fn ensure_fault_window(
    app: &AppHandle,
    port: u16,
    fault_id: &str,
    kind_text: &str,
    plugin_id: &str,
    message: &str,
    source_label: &str,
) -> anyhow::Result<()> {
    let label = super::fault_window_label(fault_id);
    let url = build_page_url(
        port,
        &[
            ("type", "fault"),
            ("window_label", label.as_str()),
            ("fault_id", fault_id),
            ("kind", kind_text),
            ("plugin_id", plugin_id),
            ("message", message),
            ("source", source_label),
        ],
    )?;
    open_dialog_window(
        app,
        DialogWindowOptions {
            label,
            kind: WindowKind::DialogFault,
            workspace_id: None,
            subject: fault_id.to_string(),
            title: super::label(app, "labels.fault_window_title"),
            url,
            width: 480.0,
            height: 280.0 + DIALOG_TITLEBAR_HEIGHT,
            position: None,
            focus: true,
            skip_taskbar: false,
            cleanup: DialogCleanup::Fault(fault_id.to_string()),
        },
    )
}

/// 创建授权弹窗：独立窗口内展示并编辑插件授权，窗口令牌绑定所属工作区与插件标识。
pub(super) fn ensure_auth_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> anyhow::Result<()> {
    let source = plugin_id.source()?;
    let plugin_name = plugin_id.plugin_name()?;
    let label = cogx_core::address::auth_window_label(workspace_id, &source, &plugin_name);
    let (workspace_name, plugin_title) = dialog_subject_labels(app, workspace_id, plugin_id);
    let url = build_page_url(
        port,
        &[
            ("type", "auth"),
            ("window_label", label.as_str()),
            ("workspace_id", workspace_id.as_str()),
            ("plugin_id", plugin_id.as_str()),
            ("workspace_name", workspace_name.as_str()),
            ("plugin_title", plugin_title.as_str()),
        ],
    )?;
    open_dialog_window(
        app,
        DialogWindowOptions {
            label,
            kind: WindowKind::DialogAuth,
            workspace_id: Some(workspace_id.clone()),
            subject: plugin_id.as_str().to_string(),
            title: super::label(app, "labels.auth_window_title"),
            url,
            width: 720.0,
            height: 640.0,
            position: None,
            focus: true,
            skip_taskbar: false,
            cleanup: DialogCleanup::Auth,
        },
    )
}

/// 创建存储配额将满提示窗：提供“我知道了”与“修改配额”两个操作。
pub(super) fn ensure_quota_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    used_bytes: u64,
    quota_bytes: u64,
) -> anyhow::Result<()> {
    let label = "quota-warning".to_string();
    let (workspace_name, plugin_title) = dialog_subject_labels(app, workspace_id, plugin_id);
    let used_mb = format!("{:.1}", used_bytes as f64 / (1024.0 * 1024.0));
    let quota_mb = format!("{:.0}", quota_bytes as f64 / (1024.0 * 1024.0));
    let url = build_page_url(
        port,
        &[
            ("type", "quota"),
            ("window_label", label.as_str()),
            ("workspace_id", workspace_id.as_str()),
            ("plugin_id", plugin_id.as_str()),
            ("workspace_name", workspace_name.as_str()),
            ("plugin_title", plugin_title.as_str()),
            ("used_mb", used_mb.as_str()),
            ("quota_mb", quota_mb.as_str()),
        ],
    )?;
    open_dialog_window(
        app,
        DialogWindowOptions {
            label,
            kind: WindowKind::DialogAuth,
            workspace_id: Some(workspace_id.clone()),
            subject: plugin_id.as_str().to_string(),
            title: super::label(app, "labels.quota_window_title"),
            url,
            width: 420.0,
            height: 220.0 + DIALOG_TITLEBAR_HEIGHT,
            position: None,
            focus: true,
            skip_taskbar: false,
            cleanup: DialogCleanup::Quota,
        },
    )
}

/// 关闭指定授权提示窗。
pub(super) fn close_auth_window(app: &AppHandle, window_label: &str) {
    crate::window::close_window_by_label(app, window_label);
}

// 计算下一张通知卡的位置：右下角向上堆叠，已有卡片越多越靠上。
fn next_notification_position(app: &AppHandle) -> (f64, f64) {
    let mut existing = 0usize;
    for label in app.webview_windows().keys() {
        if cogx_core::address::is_notify_label(label) {
            existing += 1;
        }
    }
    let fallback_x = 0.0;
    let fallback_y = 0.0;
    let monitor = match app.primary_monitor() {
        Ok(Some(value)) => value,
        _ => return (fallback_x, fallback_y),
    };
    let scale = monitor.scale_factor();
    if !scale.is_finite() || scale <= 0.0 {
        return (fallback_x, fallback_y);
    }
    let position = monitor.position();
    let size = monitor.size();
    let monitor_x = f64::from(position.x) / scale;
    let monitor_y = f64::from(position.y) / scale;
    let monitor_width = f64::from(size.width) / scale;
    let monitor_height = f64::from(size.height) / scale;
    let card_width = 340.0;
    let card_height = 96.0 + DIALOG_TITLEBAR_HEIGHT;
    let x = monitor_x + (monitor_width - card_width - 16.0).max(0.0);
    let y = monitor_y
        + (monitor_height - card_height - 16.0 - (existing as f64) * (card_height + 8.0)).max(0.0);
    (x, y)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::build_page_url;

    // 覆盖：故障弹窗 URL 只携带故障类型、插件标识与原始诊断信息，不携带 Rust 生成的文案。
    #[test]
    fn builds_fault_dialog_url_with_raw_fault_fields() -> anyhow::Result<()> {
        let url = build_page_url(
            51234,
            &[
                ("type", "fault"),
                ("fault_id", "n-3"),
                ("kind", "ready_timeout"),
                ("plugin_id", "local.pet"),
                ("message", "ready handshake timed out"),
                ("source", "Demo · local.pet"),
            ],
        )?;
        let pairs: Vec<(String, String)> = url
            .query_pairs()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        assert!(pairs.contains(&("type".to_string(), "fault".to_string())));
        assert!(pairs.contains(&("kind".to_string(), "ready_timeout".to_string())));
        assert!(pairs.contains(&("plugin_id".to_string(), "local.pet".to_string())));
        assert!(pairs.contains(&(
            "message".to_string(),
            "ready handshake timed out".to_string()
        )));
        assert!(!pairs.iter().any(|(key, _)| key == "title"));
        Ok(())
    }

    // 覆盖：通知与确认落在 cogx.localhost，共用 dialog.html 并以 type 区分且参数正确编码。
    #[test]
    fn builds_dialog_urls_with_type_query() -> anyhow::Result<()> {
        let notify = build_page_url(
            51234,
            &[("type", "notify"), ("id", "n-1"), ("title", "a b")],
        )?;
        assert_eq!(notify.host_str(), Some("cogx.localhost"));
        let pairs: Vec<(String, String)> = notify
            .query_pairs()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        assert!(pairs.contains(&("type".to_string(), "notify".to_string())));
        assert!(pairs.contains(&("title".to_string(), "a b".to_string())));
        let confirm = build_page_url(51234, &[("type", "confirm"), ("request_id", "n-2")])?;
        assert!(confirm.as_str().contains("type=confirm"));
        Ok(())
    }
}
