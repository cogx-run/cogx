//! 通知卡窗与确认浮窗：框架创建、位置堆叠、销毁时吊销令牌与回传清理。

use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::HOST_DOMAIN;
use cogx_core::identity::WindowKind;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindowBuilder;

/// 自绘标题栏高度（逻辑像素），窗口高度在内容区基础上追加该值。
const DIALOG_TITLEBAR_HEIGHT: f64 = 36.0;
use tauri::WindowEvent;

use super::WindowContext;

// 组装带查询参数的宿主页面地址；参数统一交给 URL 库编码。
fn build_page_url(
    host: &str,
    port: u16,
    path: &str,
    pairs: &[(&str, &str)],
) -> anyhow::Result<tauri::Url> {
    let mut url = format!("http://{host}:{port}{path}")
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
fn ensure_dialog_token(
    app: &AppHandle,
    label: &str,
    kind: WindowKind,
    workspace_id: Option<WorkspaceId>,
    subject: Option<String>,
) -> anyhow::Result<()> {
    if let Some(context) = app.try_state::<WindowContext>() {
        let label = label.to_string();
        context.server.core.call_blocking(move |core| {
            core.ensure_host_window_token(&label, kind, workspace_id, subject)
        })??;
    }
    Ok(())
}

// 弹窗创建失败时回收刚签发的令牌。
fn revoke_dialog_token(app: &AppHandle, label: &str) {
    if let Some(context) = app.try_state::<WindowContext>() {
        let label = label.to_string();
        if let Err(error) = context
            .server
            .core
            .call_blocking(move |core| core.revoke_host_window(&label))
        {
            crate::state::log_core_call_failure(&context.server, "dialog.window.cleanup", &error);
        }
    }
}

// 聚焦已存在的弹窗；命中返回 true。
fn focus_existing_dialog(app: &AppHandle, label: &str) -> bool {
    if let Some(window) = app.get_webview_window(label) {
        crate::window::focus_window(&window);
        return true;
    }
    false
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
    ensure_dialog_token(
        app,
        &label,
        WindowKind::DialogNotify,
        None,
        Some(notification_id.to_string()),
    )?;
    if app.get_webview_window(&label).is_some() {
        return Ok(());
    }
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
    let url = build_page_url(HOST_DOMAIN, port, "/dialog.html", &pairs)?;
    let (x, y) = next_notification_position(app);
    let notify_title = super::label(app, "labels.notify_window_title");
    let chrome = crate::platform::window::dialog_window_chrome();
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(notify_title)
        .inner_size(340.0, 96.0 + DIALOG_TITLEBAR_HEIGHT)
        .resizable(false)
        .decorations(chrome.decorations)
        .transparent(chrome.transparent)
        .background_color(chrome.background)
        .browser_accelerator_keys(false)
        .zoom_hotkeys_enabled(false)
        .disable_drag_drop_handler()
        .always_on_top(true)
        .focused(false)
        .skip_taskbar(true)
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler()
        .position(x, y);
    if let Some(shadow) = chrome.shadow {
        builder = builder.shadow(shadow);
    }
    let window = match builder.build() {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免遗留无主窗口令牌。
            revoke_dialog_token(app, &label);
            return Err(error.into());
        }
    };
    crate::platform::window::apply_host_window_corners(&window);
    let app_handle = app.clone();
    let label_owned = label.clone();
    let id_owned = notification_id.to_string();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed)
            && let Some(context) = app_handle.try_state::<WindowContext>()
        {
            let label_inner = label_owned.clone();
            let id_inner = id_owned.clone();
            if let Err(error) = context.server.core.call_blocking(move |core| {
                core.revoke_host_window(&label_inner);
                core.forget_notification(&id_inner);
            }) {
                crate::state::log_core_call_failure(&context.server, "dialog.notify.close", &error);
            }
        }
    });
    let _ = window.show();
    Ok(())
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
    ensure_dialog_token(
        app,
        &label,
        WindowKind::DialogConfirm,
        None,
        Some(request_id.to_string()),
    )?;
    if focus_existing_dialog(app, &label) {
        return Ok(());
    }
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
    let url = build_page_url(HOST_DOMAIN, port, "/dialog.html", &pairs)?;
    let confirm_title = super::label(app, "labels.confirm_window_title");
    let chrome = crate::platform::window::dialog_window_chrome();
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(confirm_title)
        .inner_size(440.0, 240.0 + DIALOG_TITLEBAR_HEIGHT)
        .resizable(false)
        .decorations(chrome.decorations)
        .transparent(chrome.transparent)
        .background_color(chrome.background)
        .browser_accelerator_keys(false)
        .zoom_hotkeys_enabled(false)
        .disable_drag_drop_handler()
        .always_on_top(true)
        .center()
        .focused(true)
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler();
    if let Some(shadow) = chrome.shadow {
        builder = builder.shadow(shadow);
    }
    let window = match builder.build() {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免遗留无主窗口令牌。
            revoke_dialog_token(app, &label);
            return Err(error.into());
        }
    };
    crate::platform::window::apply_host_window_corners(&window);
    let app_handle = app.clone();
    let request_owned = request_id.to_string();
    let label_owned = label.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            let context = app_handle.state::<WindowContext>();
            let label_inner = label_owned.clone();
            let request_inner = request_owned.clone();
            if let Err(error) = context.server.core.call_blocking(move |core| {
                core.revoke_host_window(&label_inner);
                core.cancel_pending_confirm(&request_inner);
            }) {
                crate::state::log_core_call_failure(
                    &context.server,
                    "dialog.confirm.close",
                    &error,
                );
            }
        }
    });
    let _ = window.set_focus();
    Ok(())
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
    ensure_dialog_token(
        app,
        &label,
        WindowKind::DialogFault,
        None,
        Some(fault_id.to_string()),
    )?;
    if focus_existing_dialog(app, &label) {
        return Ok(());
    }
    let url = build_page_url(
        HOST_DOMAIN,
        port,
        "/dialog.html",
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
    let fault_title = super::label(app, "labels.fault_window_title");
    let chrome = crate::platform::window::dialog_window_chrome();
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(fault_title)
        .inner_size(480.0, 280.0 + DIALOG_TITLEBAR_HEIGHT)
        .resizable(false)
        .decorations(chrome.decorations)
        .transparent(chrome.transparent)
        .background_color(chrome.background)
        .browser_accelerator_keys(false)
        .zoom_hotkeys_enabled(false)
        .disable_drag_drop_handler()
        .always_on_top(true)
        .center()
        .focused(true)
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler();
    if let Some(shadow) = chrome.shadow {
        builder = builder.shadow(shadow);
    }
    let window = match builder.build() {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免遗留无主窗口令牌。
            revoke_dialog_token(app, &label);
            return Err(error.into());
        }
    };
    crate::platform::window::apply_host_window_corners(&window);
    let app_handle = app.clone();
    let fault_owned = fault_id.to_string();
    let label_owned = label.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed)
            && let Some(context) = app_handle.try_state::<WindowContext>()
        {
            let label_inner = label_owned.clone();
            let fault_inner = fault_owned.clone();
            if let Err(error) = context.server.core.call_blocking(move |core| {
                core.revoke_host_window(&label_inner);
                core.forget_fault(&fault_inner);
            }) {
                crate::state::log_core_call_failure(&context.server, "dialog.fault.close", &error);
            }
        }
    });
    let _ = window.set_focus();
    Ok(())
}

/// 创建授权提示窗：文案由前端按当前语言字典渲染，窗口令牌绑定所属工作区与插件标识。
pub(super) fn ensure_auth_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> anyhow::Result<()> {
    let source = plugin_id.source()?;
    let plugin_name = plugin_id.plugin_name()?;
    let label = cogx_core::address::auth_window_label(workspace_id, &source, &plugin_name);
    ensure_dialog_token(
        app,
        &label,
        WindowKind::DialogAuth,
        Some(workspace_id.clone()),
        Some(plugin_id.as_str().to_string()),
    )?;
    if focus_existing_dialog(app, &label) {
        return Ok(());
    }
    let url = build_page_url(
        HOST_DOMAIN,
        port,
        "/dialog.html",
        &[
            ("type", "auth"),
            ("window_label", label.as_str()),
            ("workspace_id", workspace_id.as_str()),
            ("plugin_id", plugin_id.as_str()),
        ],
    )?;
    let title = super::label(app, "labels.auth_window_title");
    let chrome = crate::platform::window::dialog_window_chrome();
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(title)
        .inner_size(420.0, 220.0 + DIALOG_TITLEBAR_HEIGHT)
        .resizable(false)
        .decorations(chrome.decorations)
        .transparent(chrome.transparent)
        .background_color(chrome.background)
        .browser_accelerator_keys(false)
        .zoom_hotkeys_enabled(false)
        .disable_drag_drop_handler()
        .always_on_top(true)
        .center()
        .focused(true)
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler();
    if let Some(shadow) = chrome.shadow {
        builder = builder.shadow(shadow);
    }
    let window = match builder.build() {
        Ok(value) => value,
        Err(error) => {
            revoke_dialog_token(app, &label);
            return Err(error.into());
        }
    };
    crate::platform::window::apply_host_window_corners(&window);
    let app_handle = app.clone();
    let label_owned = label.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed)
            && let Some(context) = app_handle.try_state::<WindowContext>()
        {
            let label_inner = label_owned.clone();
            if let Err(error) = context
                .server
                .core
                .call_blocking(move |core| core.revoke_host_window(&label_inner))
            {
                crate::state::log_core_call_failure(&context.server, "dialog.auth.close", &error);
            }
        }
    });
    let _ = window.set_focus();
    Ok(())
}

/// 关闭指定授权提示窗。
pub(super) fn close_auth_window(app: &AppHandle, window_label: &str) {
    crate::window::close_window_by_label(app, window_label);
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::build_page_url;
    use cogx_core::identity::HOST_DOMAIN;

    // 覆盖：故障弹窗 URL 只携带故障类型、插件标识与原始诊断信息，不携带 Rust 生成的文案。
    #[test]
    fn builds_fault_dialog_url_with_raw_fault_fields() -> anyhow::Result<()> {
        let url = build_page_url(
            HOST_DOMAIN,
            51234,
            "/dialog.html",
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
            HOST_DOMAIN,
            51234,
            "/dialog.html",
            &[("type", "notify"), ("id", "n-1"), ("title", "a b")],
        )?;
        assert_eq!(notify.host_str(), Some("cogx.localhost"));
        let pairs: Vec<(String, String)> = notify
            .query_pairs()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        assert!(pairs.contains(&("type".to_string(), "notify".to_string())));
        assert!(pairs.contains(&("title".to_string(), "a b".to_string())));
        let confirm = build_page_url(
            HOST_DOMAIN,
            51234,
            "/dialog.html",
            &[("type", "confirm"), ("request_id", "n-2")],
        )?;
        assert!(confirm.as_str().contains("type=confirm"));
        Ok(())
    }
}
