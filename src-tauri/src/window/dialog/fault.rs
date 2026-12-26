//! 故障弹窗：文案由前端按语言字典生成，销毁时吊销令牌并清理故障记录。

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

/// 创建故障弹窗：文案由前端按 language 字典生成，这里只传故障类型、插件标识与原始诊断信息。
#[allow(clippy::too_many_arguments)]
pub(crate) fn ensure_fault_window(
    app: &AppHandle,
    port: u16,
    fault_id: &str,
    kind_text: &str,
    plugin_id: &str,
    message: &str,
    source_label: &str,
) -> anyhow::Result<()> {
    let label = super::super::fault_window_label(fault_id);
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
    let fault_title = super::super::label(app, "labels.fault_window_title");
    let window = build_dialog_window(
        app,
        DialogWindowOptions {
            label: label.clone(),
            title: fault_title,
            url,
            width: 480.0,
            height: 280.0 + DIALOG_TITLEBAR_HEIGHT,
            center: true,
            position: None,
            focused: true,
            skip_taskbar: false,
        },
    )?;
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
