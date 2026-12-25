// 宿主工作区 API：列出、详情、登记、合并更新、打开、关闭、注销、移动、重新定位、排序与打开目录。

use std::path::Path;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::OkResult;
use cogx_core::contract::WorkspaceCreateParams;
use cogx_core::contract::WorkspaceIdParams;
use cogx_core::contract::WorkspaceListResult;
use cogx_core::contract::WorkspacePathParams;
use cogx_core::contract::WorkspaceReorderParams;
use cogx_core::contract::WorkspaceResult;
use cogx_core::contract::WorkspaceUpdateParams;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 列出全部工作区及打开状态。
pub(super) async fn handle_workspace_list(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let workspaces = state.core.call(|core| core.list_workspaces()).await??;
    result_value(WorkspaceListResult { workspaces })
}

/// 读取单个工作区资源。
pub(super) async fn handle_workspace_detail(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "workspace.detail")?;
    let workspace_id = parsed.workspace_id;
    let workspace = state
        .core
        .call(move |core| {
            let record = {
                let registry = core.workspace().registry();
                registry.record_or_not_found(&workspace_id)?
            };
            let open = core.is_workspace_open(&workspace_id);
            Ok::<_, anyhow::Error>(core.workspace_view(&record, open))
        })
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 登记工作区目录并初始化 `.cogx/`。
pub(super) async fn handle_workspace_create(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceCreateParams = parse_params(params, "workspace.create")?;
    let workspace = state
        .core
        .call(move |core| {
            core.register_workspace(&parsed.path, parsed.name.as_deref(), parsed.open_on_startup)
        })
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 打开指定工作区并加载运行时。
pub(super) async fn handle_workspace_open(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "workspace.open")?;
    let workspace_id = parsed.workspace_id;
    let workspace = state
        .core
        .call(move |core| core.open_workspace(&workspace_id))
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 合并更新工作区信息与偏好：只改传入的字段，返回最新工作区资源。
pub(super) async fn handle_workspace_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceUpdateParams = parse_params(params, "workspace.set")?;
    let workspace = state
        .core
        .call(move |core| core.update_workspace(&parsed))
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 关闭指定工作区并结束其运行实例。
pub(super) async fn handle_workspace_close(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "workspace.close")?;
    let workspace_id = parsed.workspace_id;
    let workspace = state
        .core
        .call(move |core| core.close_workspace(&workspace_id))
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 注销工作区：移除索引并回收短 ID，磁盘文件保留。
pub(super) async fn handle_workspace_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "workspace.delete")?;
    let workspace_id = parsed.workspace_id;
    state
        .core
        .call(move |core| core.unregister_workspace(&workspace_id))
        .await??;
    result_value(OkResult { ok: true })
}

/// 移动工作区目录并更新索引。
pub(super) async fn handle_workspace_move(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspacePathParams = parse_params(params, "workspace.move")?;
    let workspace = state
        .core
        .call(move |core| core.move_workspace(&parsed.workspace_id, Path::new(&parsed.path)))
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 重新定位失效工作区。
pub(super) async fn handle_workspace_relocate(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspacePathParams = parse_params(params, "workspace.relocate")?;
    let workspace = state
        .core
        .call(move |core| core.relocate_workspace(&parsed.workspace_id, Path::new(&parsed.path)))
        .await??;
    result_value(WorkspaceResult { workspace })
}

/// 重排工作区顺序；数组顺序即启动顺序。
pub(super) async fn handle_workspace_reorder(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceReorderParams = parse_params(params, "workspace.reorder")?;
    let workspaces = state
        .core
        .call(move |core| core.reorder_workspaces(&parsed.workspace_ids))
        .await??;
    result_value(WorkspaceListResult { workspaces })
}

/// 用工作区选择的外部编辑器（VS Code / Cursor）打开工作区目录。
pub(super) async fn handle_workspace_open_editor(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "workspace.open_editor")?;
    let workspace_id = parsed.workspace_id;
    let record = state
        .core
        .call(move |core| {
            let registry = core.workspace().registry();
            registry.record_or_not_found(&workspace_id)
        })
        .await??;
    let path = Path::new(&record.path);
    if !path.is_dir() {
        return Err(
            CogxError::not_found(format!("directory is unavailable: {}", path.display())).into(),
        );
    }
    let meta = cogx_core::read_workspace_meta(path);
    let editor = meta.preferences.external_editor;
    crate::platform::editor::launch_external_editor(editor, path)?;
    result_value(OkResult { ok: true })
}

/// 在系统文件管理器中打开工作区目录。
pub(super) async fn handle_workspace_open_dir(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "workspace.open_dir")?;
    let workspace_id = parsed.workspace_id;
    let record = state
        .core
        .call(move |core| {
            let registry = core.workspace().registry();
            registry.record_or_not_found(&workspace_id)
        })
        .await??;
    crate::platform::opener::open_directory(state.app_handle.as_ref(), Path::new(&record.path))?;
    result_value(OkResult { ok: true })
}
