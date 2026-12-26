//! 授权提示窗：令牌绑定所属工作区与插件标识，销毁时吊销令牌。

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
use super::focus_existing_dialog;

/// 创建授权提示窗：文案由前端按当前语言字典渲染，窗口令牌绑定所属工作区与插件标识。
pub(crate) fn ensure_auth_window(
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
    let title = super::super::label(app, "labels.auth_window_title");
    let window = build_dialog_window(
        app,
        DialogWindowOptions {
            label: label.clone(),
            title,
            url,
            width: 420.0,
            height: 220.0 + DIALOG_TITLEBAR_HEIGHT,
            center: true,
            position: None,
            focused: true,
            skip_taskbar: false,
        },
    )?;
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
pub(crate) fn close_auth_window(app: &AppHandle, window_label: &str) {
    crate::window::close_window_by_label(app, window_label);
}
