//! 独立详情窗口：插件详情、分屏预设编辑与说明书共用的单例宿主窗口。

use cogx_core::address::detail_window_label;
use cogx_core::address::detail_window_url;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WindowEvent;

use super::WindowContext;

/// 创建、聚焦或复用独立详情窗口；窗口销毁时回收宿主窗口令牌。
pub(super) fn ensure_detail_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
    kind: &str,
    target_id: &str,
    title: &str,
) -> anyhow::Result<()> {
    let label = detail_window_label(workspace_id, kind, target_id);
    if let Some(context) = app.try_state::<WindowContext>() {
        let label_owned = label.clone();
        let workspace_owned = workspace_id.clone();
        context.server.core.call_blocking(move |core| {
            core.ensure_host_window_token(
                &label_owned,
                WindowKind::Detail,
                Some(workspace_owned),
                None,
            )
        })??;
    }
    if let Some(window) = app.get_webview_window(&label) {
        crate::window::focus_window(&window);
        return Ok(());
    }
    let url = detail_window_url(port, workspace_id, kind, target_id, &label);
    let window = match super::build_host_window(
        app,
        super::HostWindowOptions {
            label: label.clone(),
            url,
            title: title.to_string(),
            width: 760.0,
            height: 720.0,
            min_size: Some((super::STANDALONE_WINDOW_MIN_WIDTH, 280.0)),
            placement: None,
            dock: None,
        },
    ) {
        Ok(value) => value,
        Err(error) => {
            let label_owned = label.clone();
            super::spawn_core_task(app, "detail.window.create", move |core| {
                core.revoke_host_window(&label_owned);
            });
            return Err(error);
        }
    };
    let app_handle = app.clone();
    let label_owned = label.clone();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Destroyed) {
            return;
        }
        let label_task = label_owned.clone();
        super::spawn_core_task(&app_handle, "detail.window.destroyed", move |core| {
            core.revoke_host_window(&label_task);
        });
    });
    Ok(())
}
