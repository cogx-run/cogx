//! 独立详情窗口：插件详情、分屏预设编辑与说明书共用的单例宿主窗口。

use cogx_core::address::detail_window_label;
use cogx_core::address::detail_window_url;
use cogx_core::contract::DetailKind;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
use tauri::AppHandle;

use super::SingletonWindowOptions;
use super::ensure_singleton_host_window;

/// 创建、聚焦或复用独立详情窗口；窗口销毁时回收宿主窗口令牌。
pub(super) fn ensure_detail_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
    kind: DetailKind,
    target_id: &str,
    title: &str,
) -> anyhow::Result<()> {
    let label = detail_window_label(workspace_id, kind, target_id);
    ensure_singleton_host_window(
        app,
        SingletonWindowOptions {
            url: detail_window_url(port, workspace_id, kind, target_id, &label),
            label,
            title: title.to_string(),
            width: 760.0,
            height: 720.0,
            workspace_id: workspace_id.clone(),
            window_kind: WindowKind::Detail,
            create_event: "detail.window.create",
            destroy_event: "detail.window.destroyed",
        },
    )
}
