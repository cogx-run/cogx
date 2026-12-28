//! 托盘动作执行：控制中心唤起、工作区打开与退出应用。

use std::sync::Arc;

use tauri::AppHandle;
use tauri::Manager;

use cogx_core::contract::WorkspaceId;

use crate::window;
use crate::window::WindowContext;

use super::model::TrayAction;

/// 执行托盘菜单动作；窗口层操作统一在主线程触发，Core 调用一律异步提交。
pub(super) fn handle_action(app: &AppHandle, action: TrayAction) {
    match action {
        TrayAction::ShowControl => {
            let context = app.state::<WindowContext>();
            if let Err(error) = window::ensure_control_window(app, context.port) {
                window::log_failure(
                    app,
                    "tray.show_control",
                    format!("failed to show control window: {error}").as_str(),
                );
            }
        }
        TrayAction::OpenWorkspace(raw_id) => {
            if let Ok(workspace_id) = WorkspaceId::parse(&raw_id) {
                open_workspace_async(app, workspace_id);
            }
        }
        TrayAction::Quit => app.exit(0),
        TrayAction::Unknown => {}
    }
}

// 异步打开工作区；失败写日志，不阻塞托盘主线程。
fn open_workspace_async(app: &AppHandle, workspace_id: WorkspaceId) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let core = context.server.core.clone();
    let server = Arc::clone(&context.server);
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        match core
            .call(move |core| core.open_workspace(&workspace_id))
            .await
        {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => window::log_failure(
                &app_handle,
                "tray.open_workspace",
                format!("failed to open workspace from tray: {error}").as_str(),
            ),
            Err(error) => {
                crate::state::log_core_call_failure(&server, "tray.open_workspace", &error);
            }
        }
    });
}
