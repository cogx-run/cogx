//! 独立文件预览窗口：按工作区与相对路径创建或聚焦单例窗口。

use cogx_core::address::file_preview_url;
use cogx_core::address::file_preview_window_label;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
use tauri::AppHandle;

use super::SingletonWindowOptions;
use super::ensure_singleton_host_window;

/// 创建、聚焦或复用独立文件预览窗口；窗口销毁时回收宿主窗口令牌。
pub(super) fn ensure_file_preview_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
    path: &str,
    title: &str,
) -> anyhow::Result<()> {
    let label = file_preview_window_label(workspace_id, path);
    ensure_singleton_host_window(
        app,
        SingletonWindowOptions {
            url: file_preview_url(port, workspace_id, path, &label),
            label,
            title: format!("CogX · {title}"),
            width: 920.0,
            height: 700.0,
            workspace_id: workspace_id.clone(),
            window_kind: WindowKind::FilePreview,
            create_event: "file.window.create",
            destroy_event: "file.window.destroyed",
        },
    )
}
