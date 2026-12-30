// 宿主工作区资源管理器 API：按入参工作区短 ID 读取目录与只读文件预览，任意宿主窗口均可调用。

use std::path::PathBuf;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::OkResult;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::host_api::WorkspaceFileListParams;
use cogx_core::contract::host_api::WorkspaceFileOpenParams;
use cogx_core::contract::host_api::WorkspaceFileOpenWithParams;
use cogx_core::contract::host_api::WorkspaceFileReadParams;
use cogx_core::contract::host_api::WorkspaceFileSearchParams;
use cogx_core::contract::host_api::WorkspaceIdParams;
use cogx_core::contract::host_api::WorkspaceTabTargetParams;
use cogx_core::contract::host_api::WorkspaceTabsCloseAllParams;
use cogx_core::contract::host_api::WorkspaceTabsReorderParams;
use cogx_core::runtime::WindowRequest;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

// 解析工作区内的相对路径，返回规范根下的绝对路径与名称；`require_file` 为真时拒绝目录。
async fn resolve_workspace_entry(
    state: &Arc<ServerState>,
    workspace_id: WorkspaceId,
    path: &str,
    require_file: bool,
) -> anyhow::Result<(PathBuf, String)> {
    let id_for_record = workspace_id.clone();
    let record = state
        .core
        .call(move |core| {
            let registry = core.workspace().registry();
            registry.record_or_not_found(&id_for_record)
        })
        .await??;
    let validated = cogx_core::file::validate_explorer_relative_path(path)?;
    let root = PathBuf::from(&record.path);
    let canonical_root = cogx_fs::canonicalize(&root).map_err(|error| {
        CogxError::internal(format!("failed to resolve workspace root: {error}"))
    })?;
    let resolved = cogx_core::file::resolve_within_root(&canonical_root, &validated)?;
    let metadata = match cogx_fs::metadata(&resolved) {
        Ok(value) => value,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(CogxError::not_found("workspace file not found").into());
        }
        Err(error) => {
            return Err(
                CogxError::internal(format!("failed to inspect workspace file: {error}")).into(),
            );
        }
    };
    if require_file && !metadata.is_file() {
        return Err(CogxError::invalid_argument("workspace path is not a file").into());
    }
    let name = validated
        .rsplit('/')
        .next()
        .unwrap_or(validated.as_str())
        .to_string();
    Ok((resolved, name))
}

// 解析工作区内的相对文件路径（要求必须是文件）。
async fn resolve_workspace_file(
    state: &Arc<ServerState>,
    workspace_id: WorkspaceId,
    path: &str,
) -> anyhow::Result<(PathBuf, String)> {
    resolve_workspace_entry(state, workspace_id, path, true).await
}

/// `workspace.files.list`：列出指定工作区目录的单层内容。
pub(super) async fn handle_workspace_files_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceFileListParams = parse_params(params, "workspace.files.list")?;
    let workspace_id = parsed.workspace_id;
    let path = parsed.path;
    let result = state
        .core
        .call(move |core| core.workspace_files_list(&workspace_id, &path))
        .await??;
    result_value(result)
}

/// `workspace.files.read`：读取工作区文件的只读预览。
pub(super) async fn handle_workspace_files_read(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceFileReadParams = parse_params(params, "workspace.files.read")?;
    let workspace_id = parsed.workspace_id;
    let path = parsed.path;
    let result = state
        .core
        .call(move |core| core.workspace_file_preview(&workspace_id, &path))
        .await??;
    result_value(result)
}

/// `workspace.files.search`：搜索工作区文件名与文本内容。
pub(super) async fn handle_workspace_files_search(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceFileSearchParams = parse_params(params, "workspace.files.search")?;
    let workspace_id = parsed.workspace_id;
    let query = parsed.query;
    let limit = parsed.limit;
    let result = state
        .core
        .call(move |core| core.workspace_files_search(&workspace_id, &query, limit))
        .await??;
    result_value(result)
}

/// `workspace.files.open`：由 Rust 解析文件处理器、打开或激活文件标签页并推送变化。
pub(super) async fn handle_workspace_files_open(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceFileOpenParams = parse_params(params, "workspace.files.open")?;
    let workspace_id = parsed.workspace_id;
    let path = parsed.path;
    let result = state
        .core
        .call(move |core| core.workspace_open_file(&workspace_id, &path))
        .await??;
    result_value(result)
}

/// `workspace.files.open_with`：用指定启动器或系统默认程序打开工作区文件。
pub(super) async fn handle_workspace_files_open_with(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceFileOpenWithParams = parse_params(params, "workspace.files.open_with")?;
    let workspace_id = parsed.workspace_id.clone();
    let (resolved, _name) =
        resolve_workspace_entry(state, workspace_id.clone(), &parsed.path, false).await?;
    let detail;
    if let Some(launcher_id) = parsed.launcher_id.clone() {
        let launchers =
            super::launcher::resolve_launchers(state, std::slice::from_ref(&launcher_id)).await?;
        let Some(launcher) = launchers
            .into_iter()
            .find(|item| item.launcher_id == launcher_id)
        else {
            return Err(CogxError::not_found(format!("launcher not found: {launcher_id}")).into());
        };
        crate::platform::launcher::launch(&launcher, &resolved, state.app_handle.as_ref())?;
        detail = format!("launcher={launcher_id}");
    } else {
        crate::platform::opener::open_file(state.app_handle.as_ref(), &resolved)?;
        detail = "launcher=system".to_string();
    }
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        None,
        "workspace.files",
        "OPENED_WITH",
        Some(format!("path={} {detail}", parsed.path).as_str()),
    );
    result_value(OkResult { ok: true })
}

/// `workspace.files.open_window`：请求窗口层打开独立文件预览窗口。
pub(super) async fn handle_workspace_files_open_window(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceFileOpenParams = parse_params(params, "workspace.files.open_window")?;
    let workspace_id = parsed.workspace_id.clone();
    let (_resolved, name) =
        resolve_workspace_file(state, workspace_id.clone(), &parsed.path).await?;
    let ws = workspace_id.clone();
    let path = parsed.path.clone();
    state
        .core
        .call(move |core| {
            core.request_window(WindowRequest::OpenFilePreview {
                workspace_id: ws,
                path,
                title: name,
            });
        })
        .await?;
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        None,
        "workspace.files",
        "OPEN_WINDOW",
        Some(format!("path={}", parsed.path).as_str()),
    );
    result_value(OkResult { ok: true })
}

/// `workspace.files.reveal`：在系统文件管理器中显示并选中工作区文件。
pub(super) async fn handle_workspace_files_reveal(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceFileOpenParams = parse_params(params, "workspace.files.reveal")?;
    let workspace_id = parsed.workspace_id.clone();
    let (resolved, _name) =
        resolve_workspace_entry(state, workspace_id.clone(), &parsed.path, false).await?;
    crate::platform::opener::reveal_in_file_manager(state.app_handle.as_ref(), &resolved)?;
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        None,
        "workspace.files",
        "REVEALED",
        Some(format!("path={}", parsed.path).as_str()),
    );
    result_value(OkResult { ok: true })
}

/// `workspace.tabs.list`：读取工作区标签页列表与当前激活项。
pub(super) async fn handle_workspace_tabs_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "workspace.tabs.list")?;
    let workspace_id = parsed.workspace_id;
    let result = state
        .core
        .call(move |core| core.workspace_tabs_list(&workspace_id))
        .await??;
    result_value(result)
}

/// `workspace.tabs.activate`：激活工作区指定标签页并推送变化。
pub(super) async fn handle_workspace_tabs_activate(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceTabTargetParams = parse_params(params, "workspace.tabs.activate")?;
    let workspace_id = parsed.workspace_id;
    let tab_id = parsed.tab_id;
    let result = state
        .core
        .call(move |core| core.workspace_tab_activate(&workspace_id, &tab_id))
        .await??;
    result_value(result)
}

/// `workspace.tabs.close`：关闭工作区指定标签页并推送变化。
pub(super) async fn handle_workspace_tabs_close(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceTabTargetParams = parse_params(params, "workspace.tabs.close")?;
    let workspace_id = parsed.workspace_id;
    let tab_id = parsed.tab_id;
    let result = state
        .core
        .call(move |core| core.workspace_tab_close(&workspace_id, &tab_id))
        .await??;
    result_value(result)
}

/// `workspace.tabs.reorder`：调整标签页顺序（仅内存）并推送变化。
pub(super) async fn handle_workspace_tabs_reorder(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceTabsReorderParams = parse_params(params, "workspace.tabs.reorder")?;
    let workspace_id = parsed.workspace_id;
    let tab_ids = parsed.tab_ids;
    let result = state
        .core
        .call(move |core| core.workspace_tabs_reorder(&workspace_id, &tab_ids))
        .await??;
    result_value(result)
}

/// `workspace.tabs.close_all`：关闭工作区全部标签页（含文件预览）并推送变化。
pub(super) async fn handle_workspace_tabs_close_all(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceTabsCloseAllParams = parse_params(params, "workspace.tabs.close_all")?;
    let workspace_id = parsed.workspace_id;
    let result = state
        .core
        .call(move |core| core.workspace_tabs_close_all(&workspace_id))
        .await??;
    result_value(result)
}
