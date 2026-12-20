//! 通知卡窗与确认浮窗：框架创建、位置堆叠、销毁时吊销令牌与回传清理。

use cogx_core::contract::PluginFault;
use cogx_core::contract::PluginFaultKind;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::DIALOG_DOMAIN;
use cogx_core::identity::WindowKind;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindowBuilder;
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

// 在宿主窗口中创建一张通知卡：无边框、置顶、不抢焦点并叠在右下角；归属控制中心 dialog 子域。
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
) -> anyhow::Result<()> {
    let label = super::notification_window_label(notification_id);
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.ensure_host_window_token(
            &label,
            WindowKind::DialogNotify,
            None,
            Some(notification_id.to_string()),
        )?;
    }
    if app.get_webview_window(&label).is_some() {
        return Ok(());
    }
    let url = build_page_url(
        DIALOG_DOMAIN,
        port,
        "/dialog.html",
        &[
            ("type", "notify"),
            ("window_label", label.as_str()),
            ("id", notification_id),
            ("workspace_id", workspace_id.as_str()),
            ("plugin_id", plugin_id.as_str()),
            ("title", title),
            ("body", body),
            ("source", source_label),
        ],
    )?;
    let (x, y) = next_notification_position(app);
    let window = match WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title("CogX 通知")
        .inner_size(340.0, 96.0)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .focused(false)
        .skip_taskbar(true)
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler()
        .position(x, y)
        .build()
    {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免遗留无主窗口令牌。
            if let Some(context) = app.try_state::<WindowContext>() {
                context.server.revoke_host_window(&label);
            }
            return Err(error.into());
        }
    };
    let app_handle = app.clone();
    let label_owned = label.clone();
    let id_owned = notification_id.to_string();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed)
            && let Some(context) = app_handle.try_state::<WindowContext>()
        {
            context.server.revoke_host_window(&label_owned);
            context.server.forget_notification(&id_owned);
        }
    });
    let _ = window.show();
    Ok(())
}

// 计算下一张通知卡的位置：右下角向上堆叠，已有卡片越多越靠上。
fn next_notification_position(app: &AppHandle) -> (f64, f64) {
    let mut existing = 0usize;
    for label in app.webview_windows().keys() {
        if label.starts_with("notify-") {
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
    let card_height = 96.0;
    let x = monitor_x + (monitor_width - card_width - 16.0).max(0.0);
    let y = monitor_y + (monitor_height - card_height - 16.0 - (existing as f64) * 104.0).max(0.0);
    (x, y)
}

// 创建确认浮窗：居中置顶，归属控制中心 dialog 子域；窗口销毁时吊销令牌并把挂起请求按取消处理。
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
) -> anyhow::Result<()> {
    let label = super::confirm_window_label(request_id);
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.ensure_host_window_token(
            &label,
            WindowKind::DialogConfirm,
            None,
            Some(request_id.to_string()),
        )?;
    }
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let url = build_page_url(
        DIALOG_DOMAIN,
        port,
        "/dialog.html",
        &[
            ("type", "confirm"),
            ("window_label", label.as_str()),
            ("request_id", request_id),
            ("title", title),
            ("message", message),
            ("confirm_text", confirm_text),
            ("cancel_text", cancel_text),
            ("source", source_label),
        ],
    )?;
    let window = match WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title("CogX 确认")
        .inner_size(440.0, 240.0)
        .resizable(false)
        .always_on_top(true)
        .center()
        .focused(true)
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler()
        .build()
    {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免遗留无主窗口令牌。
            if let Some(context) = app.try_state::<WindowContext>() {
                context.server.revoke_host_window(&label);
            }
            return Err(error.into());
        }
    };
    let app_handle = app.clone();
    let request_owned = request_id.to_string();
    let label_owned = label.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            let context = app_handle.state::<WindowContext>();
            context.server.revoke_host_window(&label_owned);
            context.server.cancel_pending_confirm(&request_owned);
        }
    });
    let _ = window.set_focus();
    Ok(())
}

// 生成故障弹窗的标题与说明文案：按故障类型给出原因，并附上宿主记录的原始信息。
pub(super) fn fault_dialog_content(fault: &PluginFault) -> (&'static str, String) {
    let detail = fault.message.trim();
    match fault.kind {
        PluginFaultKind::ReadyTimeout => (
            "插件启动超时",
            format!(
                "插件 {} 在启动阶段未完成 API 握手，可能页面加载失败或脚本卡住。\n详情：{detail}",
                fault.plugin_id.as_str()
            ),
        ),
        PluginFaultKind::PageStateTimeout => (
            "插件页面无响应",
            format!(
                "插件 {} 长时间未同步页面状态，可能已卡住或被系统挂起。\n详情：{detail}",
                fault.plugin_id.as_str()
            ),
        ),
    }
}

// 创建故障弹窗：居中置顶，归属控制中心 dialog 子域；窗口销毁时吊销令牌并清理挂起记录。
#[allow(clippy::too_many_arguments)]
pub(super) fn ensure_fault_window(
    app: &AppHandle,
    port: u16,
    fault_id: &str,
    kind_text: &str,
    title: &str,
    message: &str,
    source_label: &str,
) -> anyhow::Result<()> {
    let label = super::fault_window_label(fault_id);
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.ensure_host_window_token(
            &label,
            WindowKind::DialogFault,
            None,
            Some(fault_id.to_string()),
        )?;
    }
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let url = build_page_url(
        DIALOG_DOMAIN,
        port,
        "/dialog.html",
        &[
            ("type", "fault"),
            ("window_label", label.as_str()),
            ("fault_id", fault_id),
            ("kind", kind_text),
            ("title", title),
            ("message", message),
            ("source", source_label),
        ],
    )?;
    let window = match WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title("CogX 插件故障")
        .inner_size(480.0, 280.0)
        .resizable(false)
        .always_on_top(true)
        .center()
        .focused(true)
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler()
        .build()
    {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免遗留无主窗口令牌。
            if let Some(context) = app.try_state::<WindowContext>() {
                context.server.revoke_host_window(&label);
            }
            return Err(error.into());
        }
    };
    let app_handle = app.clone();
    let fault_owned = fault_id.to_string();
    let label_owned = label.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed)
            && let Some(context) = app_handle.try_state::<WindowContext>()
        {
            context.server.revoke_host_window(&label_owned);
            context.server.forget_fault(&fault_owned);
        }
    });
    let _ = window.set_focus();
    Ok(())
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::build_page_url;
    use super::fault_dialog_content;
    use cogx_core::contract::PluginFault;
    use cogx_core::contract::PluginFaultKind;
    use cogx_core::contract::PluginId;
    use cogx_core::contract::WorkspaceId;
    use cogx_core::identity::DIALOG_DOMAIN;

    // 覆盖：故障弹窗按故障类型给出中文标题与原因说明，并带上原始详情。
    #[test]
    fn builds_fault_dialog_content() -> anyhow::Result<()> {
        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_id = PluginId::parse("local.pet")?;
        let ready = PluginFault {
            kind: PluginFaultKind::ReadyTimeout,
            workspace_id: workspace_id.clone(),
            plugin_id: plugin_id.clone(),
            domain: "pet.local.w-00.localhost".to_string(),
            message: "ready handshake timed out".to_string(),
        };
        let (title, message) = fault_dialog_content(&ready);
        assert_eq!(title, "插件启动超时");
        assert!(message.contains("local.pet"));
        assert!(message.contains("ready handshake timed out"));
        let silent = PluginFault {
            kind: PluginFaultKind::PageStateTimeout,
            workspace_id,
            plugin_id,
            domain: "pet.local.w-00.localhost".to_string(),
            message: "plugin page state sync timed out".to_string(),
        };
        let (title, message) = fault_dialog_content(&silent);
        assert_eq!(title, "插件页面无响应");
        assert!(message.contains("plugin page state sync timed out"));
        Ok(())
    }

    // 覆盖：通知与确认落在 dialog.cogx.localhost，共用 dialog.html 并以 type 区分且参数正确编码。
    #[test]
    fn builds_dialog_urls_with_type_query() -> anyhow::Result<()> {
        let notify = build_page_url(
            DIALOG_DOMAIN,
            51234,
            "/dialog.html",
            &[("type", "notify"), ("id", "n-1"), ("title", "a b")],
        )?;
        assert_eq!(notify.host_str(), Some("dialog.cogx.localhost"));
        let pairs: Vec<(String, String)> = notify
            .query_pairs()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        assert!(pairs.contains(&("type".to_string(), "notify".to_string())));
        assert!(pairs.contains(&("title".to_string(), "a b".to_string())));
        let confirm = build_page_url(
            DIALOG_DOMAIN,
            51234,
            "/dialog.html",
            &[("type", "confirm"), ("request_id", "n-2")],
        )?;
        assert!(confirm.as_str().contains("type=confirm"));
        Ok(())
    }
}
