// 宿主数据管理 API：插件占用与指标报告、残留数据扫描、单类清理与一键清理。
//
// 领域逻辑（报告组装、残留扫描、清理编排）在 Core 完成，这里只做参数解析、异步调度与结果包装。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::ResidualCleanupOutcome;
use cogx_core::contract::DataReportParams;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceCleanupParams;
use cogx_core::contract::WorkspaceCleanupTarget;
use cogx_core::contract::WorkspaceId;
use cogx_core::runtime::workspace::build_data_report;
use cogx_core::runtime::workspace::build_residual_report;
use serde_json::Value;
use serde_json::json;

use super::params::parse_workspace_id;
use super::params::parse_workspace_plugin;
use super::parse_params;
use crate::state::ServerState;

/// 生成工作区数据管理报告：异步扫描磁盘占用、读取启动阶段与内存指标；
/// 仅在 `record_usage` 为真时写入 usage 快照日志，普通读取不产生写盘副作用。
pub(super) async fn handle_data_report(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: DataReportParams = parse_params(params, "data.report")?;
    let workspace_id = parsed.workspace_id;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let quota_runtime = Arc::clone(&runtime);
    // 报告要读取启动日志，先刷出写线程队列避免漏掉最近一次启动。
    state.logger().flush();
    let log_root = state.logger().root().to_path_buf();
    let report_workspace = workspace_id.clone();
    let memory_snapshot = state.plugin_memory_snapshot();
    let cogx_memory_bytes = state.metrics_port().current_process_memory_bytes();
    let report = tokio::task::spawn_blocking(move || {
        build_data_report(
            &runtime,
            &report_workspace,
            &log_root,
            &memory_snapshot,
            cogx_memory_bytes,
        )
    })
    .await
    .map_err(|error| CogxError::internal(format!("data report task failed: {error}")))??;
    // 占用快照只在显式采样时写入 usage 日志；配额从授权记录读取，CogX 自身内存只留在响应里，不落盘。
    if parsed.record_usage {
        for plugin in &report.plugins {
            let quota_mb = quota_runtime
                .permissions()
                .read_record(&plugin.plugin_id)
                .quota_mb;
            state.logger().log_usage(
                &workspace_id,
                &plugin.plugin_id,
                plugin.code_bytes,
                plugin.data_bytes,
                cogx_core::quota_mb_to_bytes(quota_mb),
                plugin.last_write_at,
                plugin.memory_bytes,
            );
        }
    }
    state
        .workspace()
        .cache_data_report(&workspace_id, report.clone());
    Ok(json!({ "report": report }))
}

/// 扫描工作区残留数据（未收藏插件的存储、授权、配置与备份）。
pub(super) fn handle_data_residuals(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "data.residuals")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let report = build_residual_report(&runtime, &workspace_id)?;
    Ok(json!({ "report": report }))
}

/// 合并清理入口：按目标选择重置配置、删除数据、清除授权或清理全部残留。
pub(super) async fn handle_data_cleanup(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceCleanupParams = parse_params(params, "data.cleanup")?;
    let target = parsed.target;
    if target == WorkspaceCleanupTarget::All {
        let outcome = cleanup_residuals(state, &parsed.workspace_id).await?;
        return Ok(json!({
            "freed_bytes": outcome.freed_bytes,
            "plugin_count": outcome.plugin_count,
            "theme_backup_count": outcome.theme_backup_count,
        }));
    }
    let plugin_id = parsed
        .plugin_id
        .ok_or_else(|| CogxError::invalid_argument("plugin_id is required for data.cleanup"))?;
    let freed_bytes = if target == WorkspaceCleanupTarget::Config {
        state
            .core
            .reset_plugin_config(&parsed.workspace_id, &plugin_id)?
    } else if target == WorkspaceCleanupTarget::Storage {
        state
            .core
            .delete_plugin_storage(&parsed.workspace_id, &plugin_id)?
    } else {
        state
            .core
            .clear_plugin_auth(&parsed.workspace_id, &plugin_id)?
    };
    Ok(json!({ "freed_bytes": freed_bytes, "plugin_count": 0, "theme_backup_count": 0 }))
}

/// 清除单个 Weblet 插件按工作区隔离的站点数据 profile；先结束运行实例再清理。
pub(super) async fn handle_data_clear_site_data(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "data.clear_site_data")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    runtime.rescan()?;
    let is_weblet = runtime
        .scanned_plugin(&plugin_id)
        .map(|plugin| plugin.meta.weblet.is_some())
        .unwrap_or(false);
    if !is_weblet {
        return Err(CogxError::new(ErrorCode::NotSupported, "plugin is not a weblet").into());
    }
    state.terminate_plugin_instance(&workspace_id, &plugin_id);
    state.notify_plugins_changed(&workspace_id);
    let cleared = remove_weblet_profile(state, &workspace_id, &plugin_id).await?;
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        Some(&plugin_id),
        "workspace.data",
        "SITE_DATA_CLEARED",
        Some(format!("cleared={cleared}").as_str()),
    );
    Ok(json!({ "cleared": cleared }))
}

// 调用运行环境删除 Weblet profile；关闭窗口是异步的，短暂重试几次再报错。
async fn remove_weblet_profile(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> anyhow::Result<bool> {
    let Some(app) = &state.app_handle else {
        return Ok(false);
    };
    let profile = cogx_core::weblet::profile_identifier(workspace_id, plugin_id);
    let mut last_error: Option<String> = None;
    for attempt in 0..3u32 {
        match app.remove_profile(profile).await {
            Ok(()) => return Ok(true),
            Err(error) => {
                last_error = Some(error.to_string());
                if attempt < 2 {
                    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                }
            }
        }
    }
    Err(CogxError::internal(format!(
        "failed to remove weblet site data: {}",
        last_error.unwrap_or_else(|| "unknown error".to_string())
    ))
    .into())
}

/// 一键清理工作区全部残留数据，并清理被清理插件的 Weblet 站点数据。
async fn cleanup_residuals(
    state: &Arc<ServerState>,
    workspace_id: &WorkspaceId,
) -> anyhow::Result<ResidualCleanupOutcome> {
    let runtime = state.workspace_runtime(workspace_id)?;
    let (entries, outcome) = state.core.cleanup_residuals(workspace_id, &runtime)?;
    // Weblet 站点数据由运行环境管理，需要逐个调用 remove_profile；失败只记警告不阻断清理。
    for entry in &entries {
        let is_weblet = runtime
            .scanned_plugin(&entry.plugin_id)
            .map(|plugin| plugin.meta.weblet.is_some())
            .unwrap_or(false);
        if !is_weblet {
            continue;
        }
        state.terminate_plugin_instance(workspace_id, &entry.plugin_id);
        if let Err(error) = remove_weblet_profile(state, workspace_id, &entry.plugin_id).await {
            state.logger().log_system(
                "warn",
                Some(workspace_id),
                Some(&entry.plugin_id),
                "workspace.data",
                "SITE_DATA_CLEAR_FAILED",
                Some(error.to_string().as_str()),
            );
        }
    }
    Ok(outcome)
}
