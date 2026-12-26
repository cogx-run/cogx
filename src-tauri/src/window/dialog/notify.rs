//! 通知卡窗：右下角堆叠、无边框置顶、不抢焦点，销毁时吊销令牌并清理通知记录。

use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::HOST_DOMAIN;
use cogx_core::identity::WindowKind;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WindowEvent;

use super::super::WindowContext;
use super::DIALOG_TITLEBAR_HEIGHT;
use super::DialogWindowOptions;
use super::build_dialog_window;
use super::build_page_url;
use super::ensure_dialog_token;

/// 在宿主窗口中创建一张通知卡：无边框、置顶、不抢焦点并叠在右下角；归属控制中心 dialog 子域。
#[allow(clippy::too_many_arguments)]
pub(crate) fn ensure_notification_window(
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
    let label = super::super::notification_window_label(notification_id);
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
    let notify_title = super::super::label(app, "labels.notify_window_title");
    let window = build_dialog_window(
        app,
        DialogWindowOptions {
            label: label.clone(),
            title: notify_title,
            url,
            width: 340.0,
            height: 96.0 + DIALOG_TITLEBAR_HEIGHT,
            center: false,
            position: Some((x, y)),
            focused: false,
            skip_taskbar: true,
        },
    )?;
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
