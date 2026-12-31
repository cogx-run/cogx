// 宿主工作区资源管理器 API：按入参工作区短 ID 读取目录与只读文件预览，任意宿主窗口均可调用。

use std::path::PathBuf;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::host_api::WorkspaceFileCreateParams;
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

use super::ok_result;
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
        .call(move |core| core.workspace_record(&id_for_record))
        .await??;
    let root = PathBuf::from(&record.path);
    let (resolved, validated, _) =
        cogx_core::workspace_explorer::resolve_workspace_entry(&root, path, require_file)?;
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
    parsed: WorkspaceFileListParams,
) -> anyhow::Result<Value> {
    let workspace_id = parsed.workspace_id;
    let path = parsed.path;
    let result = state
        .core
        .call(move |core| core.workspace_files_list(&workspace_id, &path))
        .await??;
    result_value(result)
}

/// `file.create`：在工作区目录内新建空文件，返回新建条目并记录行为日志。
pub(super) async fn handle_workspace_files_create(
    state: &Arc<ServerState>,
    parsed: WorkspaceFileCreateParams,
) -> anyhow::Result<Value> {
    let workspace_id = parsed.workspace_id;
    let path = parsed.path;
    let request_workspace = workspace_id.clone();
    let request_path = path.clone();
    let result = state
        .core
        .call(move |core| core.workspace_file_create(&request_workspace, &request_path))
        .await??;
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        None,
        "workspace.files",
        "CREATED",
        Some(format!("path={path}").as_str()),
    );
    result_value(result)
}

/// `workspace.files.read`：读取工作区文件的只读预览。
pub(super) async fn handle_workspace_files_read(
    state: &Arc<ServerState>,
    parsed: WorkspaceFileReadParams,
) -> anyhow::Result<Value> {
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
    parsed: WorkspaceFileSearchParams,
) -> anyhow::Result<Value> {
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
    parsed: WorkspaceFileOpenParams,
) -> anyhow::Result<Value> {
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
    parsed: WorkspaceFileOpenWithParams,
) -> anyhow::Result<Value> {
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
    ok_result()
}

/// `workspace.files.open_window`：请求窗口层打开独立文件预览窗口。
pub(super) async fn handle_workspace_files_open_window(
    state: &Arc<ServerState>,
    parsed: WorkspaceFileOpenParams,
) -> anyhow::Result<Value> {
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
    ok_result()
}

/// `workspace.files.reveal`：在系统文件管理器中显示并选中工作区文件。
pub(super) async fn handle_workspace_files_reveal(
    state: &Arc<ServerState>,
    parsed: WorkspaceFileOpenParams,
) -> anyhow::Result<Value> {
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
    ok_result()
}

/// `workspace.tabs.list`：读取工作区标签页列表与当前激活项。
pub(super) async fn handle_workspace_tabs_list(
    state: &Arc<ServerState>,
    parsed: WorkspaceIdParams,
) -> anyhow::Result<Value> {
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
    parsed: WorkspaceTabTargetParams,
) -> anyhow::Result<Value> {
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
    parsed: WorkspaceTabTargetParams,
) -> anyhow::Result<Value> {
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
    parsed: WorkspaceTabsReorderParams,
) -> anyhow::Result<Value> {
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
    parsed: WorkspaceTabsCloseAllParams,
) -> anyhow::Result<Value> {
    let workspace_id = parsed.workspace_id;
    let result = state
        .core
        .call(move |core| core.workspace_tabs_close_all(&workspace_id))
        .await??;
    result_value(result)
}
