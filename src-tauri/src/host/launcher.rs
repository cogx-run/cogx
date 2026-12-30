// 启动器管理 API：列出、扫描、直接启动、手动添加、更新、删除；存储写入统一走 Core 单写者。

use std::path::PathBuf;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::LauncherView;
use cogx_core::contract::OkResult;
use cogx_core::contract::host_api::{
    LauncherAddParams, LauncherIdParams, LauncherLaunchParams, LauncherListResult, LauncherResult,
    LauncherUpdateParams, RemovedResult,
};
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 扫描缓存目录：`~/.cogx_global/cache/launchers`。
fn launcher_cache_dir(state: &Arc<ServerState>) -> PathBuf {
    state.cache_root.join("launchers")
}

/// 解析指定启动器标识：内置与手动项直接命中；扫描项在缓存缺失时才触发一次系统扫描。
pub(super) async fn resolve_launchers(
    state: &Arc<ServerState>,
    ids: &[String],
) -> anyhow::Result<Vec<LauncherView>> {
    let mut launchers = state.core.call(|core| core.launcher_list()).await?;
    let missing_scan = ids
        .iter()
        .any(|id| id.starts_with("scan.") && !launchers.iter().any(|item| &item.launcher_id == id));
    if missing_scan && state.app_handle.is_some() {
        let cache_dir = launcher_cache_dir(state);
        let scanned =
            tokio::task::spawn_blocking(move || crate::platform::launcher::scan_system(&cache_dir))
                .await
                .map_err(|error| CogxError::internal(format!("launcher scan failed: {error}")))??;
        launchers = state
            .core
            .call(move |core| core.launcher_sync_scanned(scanned))
            .await?;
    }
    Ok(launchers)
}

/// `launcher.list`：返回内置、已缓存扫描与手动添加合并后的启动器列表，不触发扫描。
pub(super) async fn handle_launcher_list(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let (launchers, hidden, scanned, scanned_at) = state
        .core
        .call(|core| {
            (
                core.launcher_list(),
                core.launcher_hidden_list(),
                core.launcher_has_scanned(),
                core.launcher_scanned_at(),
            )
        })
        .await?;
    result_value(LauncherListResult {
        launchers,
        hidden,
        scanned,
        scanned_at,
    })
}

/// `launcher.scan`：强制重新扫描系统已安装应用并写入缓存后返回最新列表。
pub(super) async fn handle_launcher_scan(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let scanned = if state.app_handle.is_some() {
        let cache_dir = launcher_cache_dir(state);
        tokio::task::spawn_blocking(move || crate::platform::launcher::scan_system(&cache_dir))
            .await
            .map_err(|error| CogxError::internal(format!("launcher scan failed: {error}")))??
    } else {
        Vec::new()
    };
    let (launchers, hidden, scanned_at) = state
        .core
        .call(|core| {
            let launchers = core.launcher_sync_scanned(scanned);
            (
                launchers,
                core.launcher_hidden_list(),
                core.launcher_scanned_at(),
            )
        })
        .await?;
    state.logger().log_system(
        "info",
        None,
        None,
        "launcher.manage",
        "SCANNED",
        Some(format!("count={}", launchers.len()).as_str()),
    );
    result_value(LauncherListResult {
        launchers,
        hidden,
        scanned: true,
        scanned_at,
    })
}

/// `launcher.unhide`：把指定程序启动器从隐藏列表移出，恢复出现在列表与下拉框中。
pub(super) async fn handle_launcher_unhide(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LauncherIdParams = parse_params(params, "launcher.unhide")?;
    let launcher_id = parsed.launcher_id.clone();
    let removed = state
        .core
        .call(move |core| core.launcher_unhide(&launcher_id))
        .await??;
    state.logger().log_system(
        "info",
        None,
        None,
        "launcher.manage",
        "UNHIDDEN",
        Some(format!("id={} removed={removed}", parsed.launcher_id).as_str()),
    );
    result_value(RemovedResult { removed })
}

/// `launcher.launch`：直接启动指定程序启动器（不附带文件或目录路径）。
pub(super) async fn handle_launcher_launch(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LauncherLaunchParams = parse_params(params, "launcher.launch")?;
    let launcher_id = parsed.launcher_id.clone();
    let launchers = resolve_launchers(state, std::slice::from_ref(&launcher_id)).await?;
    let Some(launcher) = launchers
        .into_iter()
        .find(|item| item.launcher_id == launcher_id)
    else {
        return Err(CogxError::not_found(format!("launcher not found: {launcher_id}")).into());
    };
    crate::platform::launcher::launch_plain(&launcher, state.app_handle.as_ref())?;
    state.logger().log_system(
        "info",
        None,
        None,
        "launcher.manage",
        "LAUNCHED",
        Some(format!("id={launcher_id}").as_str()),
    );
    result_value(OkResult { ok: true })
}

/// `launcher.add`：解析手动路径后交给 Core 落盘并返回解析后的记录。
pub(super) async fn handle_launcher_add(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LauncherAddParams = parse_params(params, "launcher.add")?;
    let path = parsed.path.clone();
    let name = parsed.name.clone();
    let cache_dir = launcher_cache_dir(state);
    let record = tokio::task::spawn_blocking(move || {
        crate::platform::launcher::resolve_manual(&path, name.as_deref(), &cache_dir)
    })
    .await
    .map_err(|error| CogxError::internal(format!("launcher resolve failed: {error}")))??;
    let launcher = state
        .core
        .call(move |core| core.launcher_add(record))
        .await??;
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
    let launcher = state
        .core
        .call(move |core| core.launcher_update(&parsed))
        .await??;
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
    let launcher_id = parsed.launcher_id.clone();
    let removed = state
        .core
        .call(move |core| core.launcher_delete(&launcher_id))
        .await??;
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
