//! 单例宿主窗口公共流程：令牌签发、复用聚焦、创建失败回收与销毁清理。

use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WindowEvent;

use super::WindowContext;
use super::build_host_window;
use super::focus_window;
use super::spawn_core_task;

/// 单例宿主窗口创建参数：同一标签只保留一个窗口与一个宿主窗口令牌。
pub(crate) struct SingletonWindowOptions {
    /// 窗口标签。
    pub label: String,
    /// 窗口加载地址。
    pub url: String,
    /// 窗口标题。
    pub title: String,
    /// 首次创建宽度。
    pub width: f64,
    /// 首次创建高度。
    pub height: f64,
    /// 所属工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 窗口类别，决定令牌类型。
    pub window_kind: WindowKind,
    /// 创建失败回收令牌时记录的任务名。
    pub create_event: &'static str,
    /// 窗口销毁回收令牌时记录的任务名。
    pub destroy_event: &'static str,
}

/// 创建、聚焦或复用单例宿主窗口；创建失败与窗口销毁时回收宿主窗口令牌。
pub(crate) fn ensure_singleton_host_window(
    app: &AppHandle,
    options: SingletonWindowOptions,
) -> anyhow::Result<()> {
    let label = options.label;
    if let Some(context) = app.try_state::<WindowContext>() {
        let label_owned = label.clone();
        let workspace_owned = options.workspace_id;
        let kind = options.window_kind;
        context.server.core.call_blocking(move |core| {
            core.ensure_host_window_token(&label_owned, kind, Some(workspace_owned), None)
        })??;
    }
    if let Some(window) = app.get_webview_window(&label) {
        focus_window(&window);
        return Ok(());
    }
    let window = match build_host_window(
        app,
        super::HostWindowOptions {
            label: label.clone(),
            url: options.url,
            title: options.title,
            width: options.width,
            height: options.height,
            min_size: Some((super::STANDALONE_WINDOW_MIN_WIDTH, 280.0)),
            placement: None,
            dock: None,
        },
    ) {
        Ok(value) => value,
        Err(error) => {
            let label_owned = label.clone();
            spawn_core_task(app, options.create_event, move |core| {
                core.revoke_host_window(&label_owned);
            });
            return Err(error);
        }
    };
    let app_handle = app.clone();
    let label_owned = label;
    let destroy_event = options.destroy_event;
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Destroyed) {
            return;
        }
        let label_task = label_owned.clone();
        spawn_core_task(&app_handle, destroy_event, move |core| {
            core.revoke_host_window(&label_task);
        });
    });
    Ok(())
}
