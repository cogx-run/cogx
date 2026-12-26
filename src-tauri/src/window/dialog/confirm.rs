//! 确认浮窗：居中置顶，窗口销毁时吊销令牌并把挂起请求按取消处理。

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
use super::focus_existing_dialog;

/// 创建确认浮窗：居中置顶，归属控制中心 dialog 子域；窗口销毁时吊销令牌并把挂起请求按取消处理。
#[allow(clippy::too_many_arguments)]
pub(crate) fn ensure_confirm_window(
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
    let label = super::super::confirm_window_label(request_id);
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
    let confirm_title = super::super::label(app, "labels.confirm_window_title");
    let window = build_dialog_window(
        app,
        DialogWindowOptions {
            label: label.clone(),
            title: confirm_title,
            url,
            width: 440.0,
            height: 240.0 + DIALOG_TITLEBAR_HEIGHT,
            center: true,
            position: None,
            focused: true,
            skip_taskbar: false,
        },
    )?;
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
