// 启动器管理 API：列出、扫描、手动添加、更新、删除与用启动器打开路径。

use std::path::Path;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::host_api::{
    LauncherAddParams, LauncherIdParams, LauncherListResult, LauncherOpenParams, LauncherResult,
    LauncherUpdateParams, OkResult, RemovedResult,
};
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::launcher::LauncherService;
use crate::state::ServerState;

// 在阻塞线程池执行启动器服务操作，避免系统扫描阻塞异步运行时。
async fn run_blocking<T, F>(service: Arc<LauncherService>, task: F) -> anyhow::Result<T>
where
    T: Send + 'static,
    F: FnOnce(&LauncherService) -> anyhow::Result<T> + Send + 'static,
{
    let joined = tokio::task::spawn_blocking(move || task(&service)).await;
    match joined {
        Ok(value) => value,
        Err(error) => Err(CogxError::internal(format!("launcher task failed: {error}")).into()),
    }
}

/// `launcher.list`：返回内置、系统扫描与手动添加合并后的启动器列表。
pub(super) async fn handle_launcher_list(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let scan_enabled = state.app_handle.is_some();
    let service = Arc::clone(&state.launchers);
    let launchers = run_blocking(service, move |service| Ok(service.list(scan_enabled))).await?;
    result_value(LauncherListResult { launchers })
}

/// `launcher.scan`：强制重新扫描系统已安装应用并返回最新列表。
pub(super) async fn handle_launcher_scan(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let scan_enabled = state.app_handle.is_some();
    let service = Arc::clone(&state.launchers);
    let launchers = run_blocking(service, move |service| Ok(service.rescan(scan_enabled))).await?;
    state.logger().log_system(
        "info",
        None,
        None,
        "launcher.manage",
        "SCANNED",
        Some(format!("count={}", launchers.len()).as_str()),
    );
    result_value(LauncherListResult { launchers })
}

/// `launcher.add`：手动添加启动器并返回解析后的记录。
pub(super) async fn handle_launcher_add(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LauncherAddParams = parse_params(params, "launcher.add")?;
    let scan_enabled = state.app_handle.is_some();
    let service = Arc::clone(&state.launchers);
    let launcher = run_blocking(service, move |service| service.add(&parsed, scan_enabled)).await?;
    state.logger().log_system(
        "info",
        None,
        None,
        "launcher.manage",
        "ADDED",
        Some(format!("id={} name={}", launcher.launcher_id, launcher.name).as_str()),
    );
    result_value(LauncherResult { launcher })
}

/// `launcher.update`：合并更新启动器名称、图标、参数与能力。
pub(super) async fn handle_launcher_update(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LauncherUpdateParams = parse_params(params, "launcher.update")?;
    let scan_enabled = state.app_handle.is_some();
    let service = Arc::clone(&state.launchers);
    let launcher = run_blocking(service, move |service| {
        service.update(&parsed, scan_enabled)
    })
    .await?;
    state.logger().log_system(
        "info",
        None,
        None,
        "launcher.manage",
        "UPDATED",
        Some(format!("id={}", launcher.launcher_id).as_str()),
    );
    result_value(LauncherResult { launcher })
}

/// `launcher.delete`：删除手动或扫描到的启动器；内置项拒绝删除。
pub(super) async fn handle_launcher_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LauncherIdParams = parse_params(params, "launcher.delete")?;
    let scan_enabled = state.app_handle.is_some();
    let launcher_id = parsed.launcher_id.clone();
    let service = Arc::clone(&state.launchers);
    let removed = run_blocking(service, move |service| {
        service.delete(&launcher_id, scan_enabled)
    })
    .await?;
    state.logger().log_system(
        "info",
        None,
        None,
        "launcher.manage",
        "DELETED",
        Some(format!("id={} removed={removed}", parsed.launcher_id).as_str()),
    );
    result_value(RemovedResult { removed })
}

/// `launcher.open`：用指定启动器打开目录或文件。
pub(super) async fn handle_launcher_open(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LauncherOpenParams = parse_params(params, "launcher.open")?;
    let scan_enabled = state.app_handle.is_some();
    let launcher_id = parsed.launcher_id.clone();
    let service = Arc::clone(&state.launchers);
    let launcher = run_blocking(service, move |service| {
        Ok(service.find(&launcher_id, scan_enabled))
    })
    .await?;
    let Some(launcher) = launcher else {
        return Err(
            CogxError::not_found(format!("launcher not found: {}", parsed.launcher_id)).into(),
        );
    };
    crate::platform::launcher::launch(
        &launcher,
        Path::new(&parsed.path),
        state.app_handle.as_ref(),
    )?;
    result_value(OkResult { ok: true })
}
