// 宿主数据管理 API：插件占用与指标报告、残留数据扫描、单类清理与一键清理。
//
// 领域逻辑（报告组装、残留扫描、清理编排）在 Core 完成，这里只做参数解析、异步调度与结果包装。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::ResidualCleanupOutcome;
use cogx_core::contract::DataCleanupResult;
use cogx_core::contract::DataClearSiteDataResult;
use cogx_core::contract::DataReportParams;
use cogx_core::contract::DataReportResult;
use cogx_core::contract::DataResidualsResult;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginId;
use cogx_core::contract::ResidualEntryView;
use cogx_core::contract::SortOrder;
use cogx_core::contract::SortRule;
use cogx_core::contract::WorkspaceCleanupParams;
use cogx_core::contract::WorkspaceCleanupTarget;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::apply_sort;
use cogx_core::contract::matches_search;
use cogx_core::contract::normalize_search;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
use cogx_core::runtime::workspace::build_data_report;
use cogx_core::runtime::workspace::build_residual_report;
use serde_json::Value;

use super::params::parse_workspace_plugin;
use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 生成工作区数据管理报告：异步扫描磁盘占用、读取启动阶段与内存指标；
/// 仅在 `record_usage` 为真时写入 usage 快照日志，普通读取不产生写盘副作用。
pub(super) async fn handle_data_report(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: DataReportParams = parse_params(params, "data.report")?;
    let workspace_id = parsed.workspace_id;
    let snapshot = {
        let workspace_id = workspace_id.clone();
        state
            .core
            .call(move |core| core.data_report_snapshot(&workspace_id))
            .await??
    };
    // 报告要读取启动日志，先刷出写线程队列避免漏掉最近一次启动。
    state.logger().flush();
    let log_root = state.logger().root().to_path_buf();
    let report_workspace = workspace_id.clone();
    let memory_snapshot = state
        .core
        .call(|core| core.plugin_memory_snapshot())
        .await?;
    let cogx_memory_bytes = state.metrics_port().current_process_memory_bytes();
    let report = tokio::task::spawn_blocking(move || {
        build_data_report(
            &snapshot.root,
            &snapshot.targets,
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
        let plugin_ids: Vec<PluginId> = report
            .plugins
            .iter()
            .map(|plugin| plugin.plugin_id.clone())
            .collect();
        let quota_workspace = workspace_id.clone();
        let quotas = state
            .core
            .call(move |core| {
                let mut quotas: Vec<u32> = Vec::new();
                for plugin_id in plugin_ids {
                    quotas.push(
                        core.read_permission_record(&quota_workspace, &plugin_id)?
                            .quota_mb,
                    );
                }
                Ok::<_, anyhow::Error>(quotas)
            })
            .await??;
        for (plugin, quota_mb) in report.plugins.iter().zip(quotas) {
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
    {
        let cache_workspace = workspace_id.clone();
        let cache_report = report.clone();
        state
            .core
            .call(move |core| {
                core.workspace()
                    .cache_data_report(&cache_workspace, cache_report)
            })
            .await?;
    }
    result_value(DataReportResult { report })
}

/// 扫描工作区残留数据（未添加到工作区插件的存储、授权、配置与备份）。
pub(super) async fn handle_data_residuals(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: cogx_core::contract::DataResidualsParams = parse_params(params, "data.residuals")?;
    let workspace_id = parsed.workspace_id;
    let snapshot_workspace = workspace_id.clone();
    let snapshot = state
        .core
        .call(move |core| core.residual_report_snapshot(&snapshot_workspace))
        .await??;
    let mut report = build_residual_report(
        &snapshot.root,
        &snapshot.added,
        &snapshot.installed,
        &workspace_id,
    )?;
    if let Some(needle) = normalize_search(parsed.search.as_deref()) {
        report.entries.retain(|entry| {
            matches_search(
                &[entry.plugin_id.as_str(), entry.plugin_name.as_str()],
                &needle,
            )
        });
    }
    let rules: [SortRule<ResidualEntryView>; 2] = [
        SortRule {
            keys: &["default", "id"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| left.plugin_id.cmp(&right.plugin_id)),
        },
        SortRule {
            keys: &["size"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| {
                left.size_bytes
                    .cmp(&right.size_bytes)
                    .then_with(|| left.plugin_id.cmp(&right.plugin_id))
            }),
        },
    ];
    apply_sort(
        &mut report.entries,
        parsed.sort.as_deref(),
        parsed.order,
        &rules,
        "residual",
    )?;
    let window = resolve_page(parsed.page, parsed.page_size);
    let (page_entries, total, has_more) = paginate(report.entries, window);
    report.entries = page_entries;
    result_value(DataResidualsResult {
        report,
        page: window.page,
        page_size: window.page_size,
        total,
        has_more,
    })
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
        return result_value(DataCleanupResult {
            freed_bytes: outcome.freed_bytes,
            plugin_count: outcome.plugin_count as u64,
            theme_backup_count: outcome.theme_backup_count as u64,
        });
    }
    let plugin_id = parsed
        .plugin_id
        .ok_or_else(|| CogxError::invalid_argument("plugin_id is required for data.cleanup"))?;
    let workspace_id = parsed.workspace_id;
    let freed_bytes = if target == WorkspaceCleanupTarget::Config {
        state
            .core
            .call(move |core| core.reset_plugin_config(&workspace_id, &plugin_id))
            .await??
    } else if target == WorkspaceCleanupTarget::Storage {
        state
            .core
            .call(move |core| core.delete_plugin_storage(&workspace_id, &plugin_id))
            .await??
    } else {
        state
            .core
            .call(move |core| core.clear_plugin_auth(&workspace_id, &plugin_id))
            .await??
    };
    result_value(DataCleanupResult {
        freed_bytes,
        plugin_count: 0,
        theme_backup_count: 0,
    })
}

/// 清除单个 Weblet 插件按工作区隔离的站点数据 profile；先结束运行实例再清理。
pub(super) async fn handle_data_clear_site_data(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "data.clear_site_data")?;
    {
        let check_workspace = workspace_id.clone();
        let check_plugin = plugin_id.clone();
        let is_weblet = state
            .core
            .call(move |core| {
                let runtime = core.workspace_data_runtime(&check_workspace)?;
                runtime.rescan()?;
                let is_weblet = core.plugin_is_weblet(&check_workspace, &check_plugin);
                if is_weblet {
                    core.terminate_plugin_instance(&check_workspace, &check_plugin);
                    core.notify_plugins_changed(&check_workspace);
                }
                Ok::<_, anyhow::Error>(is_weblet)
            })
            .await??;
        if !is_weblet {
            return Err(CogxError::new(ErrorCode::NotSupported, "plugin is not a weblet").into());
        }
    }
    let cleared = remove_weblet_profile(state, &workspace_id, &plugin_id).await?;
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        Some(&plugin_id),
        "workspace.data",
        "SITE_DATA_CLEARED",
        Some(format!("cleared={cleared}").as_str()),
    );
    result_value(DataClearSiteDataResult { cleared })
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
    let cleanup_workspace = workspace_id.clone();
    let (entries, outcome) = state
        .core
        .call(move |core| core.cleanup_residuals(&cleanup_workspace))
        .await??;
    // Weblet 站点数据由运行环境管理，需要逐个调用 remove_profile；失败只记警告不阻断清理。
    for entry in &entries {
        let check_workspace = workspace_id.clone();
        let check_plugin = entry.plugin_id.clone();
        let is_weblet = state
            .core
            .call(move |core| core.plugin_is_weblet(&check_workspace, &check_plugin))
            .await?;
        if !is_weblet {
            continue;
        }
        let terminate_workspace = workspace_id.clone();
        let terminate_plugin = entry.plugin_id.clone();
        state
            .core
            .call(move |core| {
                core.terminate_plugin_instance(&terminate_workspace, &terminate_plugin)
            })
            .await?;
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
