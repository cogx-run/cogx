//! 独立文件预览窗口：按工作区与相对路径创建或聚焦单例窗口。

use cogx_core::address::file_preview_url;
use cogx_core::address::file_preview_window_label;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WindowEvent;

use super::WindowContext;

/// 创建、聚焦或复用独立文件预览窗口；窗口销毁时回收宿主窗口令牌。
pub(super) fn ensure_file_preview_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
    path: &str,
    title: &str,
) -> anyhow::Result<()> {
    let label = file_preview_window_label(workspace_id, path);
    if let Some(context) = app.try_state::<WindowContext>() {
        let label_owned = label.clone();
        let workspace_owned = workspace_id.clone();
        context.server.core.call_blocking(move |core| {
            core.ensure_host_window_token(
                &label_owned,
                WindowKind::FilePreview,
                Some(workspace_owned),
                None,
            )
        })??;
    }
    if let Some(window) = app.get_webview_window(&label) {
        crate::window::focus_window(&window);
        return Ok(());
    }
    let url = file_preview_url(port, workspace_id, path, &label);
    let window = match super::build_host_window(
        app,
        super::HostWindowOptions {
            label: label.clone(),
            url,
            title: format!("CogX · {title}"),
            width: 920.0,
            height: 700.0,
            min_size: Some((super::STANDALONE_WINDOW_MIN_WIDTH, 280.0)),
            placement: None,
            dock: None,
        },
    ) {
        Ok(value) => value,
        Err(error) => {
            let label_owned = label.clone();
            super::spawn_core_task(app, "file.window.create", move |core| {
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
        super::spawn_core_task(&app_handle, "file.window.destroyed", move |core| {
            core.revoke_host_window(&label_task);
        });
    });
    Ok(())
}
