// 宿主数据管理 API：插件占用与指标报告、残留数据扫描、单类清理与一键清理。

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::DEFAULT_STORAGE_QUOTA_BYTES;
use cogx_core::cleanup_all_residuals;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginDataView;
use cogx_core::contract::PluginId;
use cogx_core::contract::ResidualReportView;
use cogx_core::contract::WorkspaceCleanupParams;
use cogx_core::contract::WorkspaceCleanupTarget;
use cogx_core::contract::WorkspaceDataView;
use cogx_core::contract::WorkspaceId;
use cogx_core::latest_startup_phases;
use cogx_core::plugin_domain;
use cogx_core::quota_mb_to_bytes;
use cogx_core::scan_plugin_disk_stats;
use cogx_core::scan_residuals;
use cogx_core::time::now_unix_ms;
use serde_json::Value;
use serde_json::json;

use super::params::parse_workspace_id;
use super::params::parse_workspace_plugin;
use super::parse_params;
use crate::platform::metrics::current_process_memory_bytes;
use crate::state::ServerState;
use cogx_core::runtime::WorkspaceRuntime;

/// 生成工作区数据管理报告：异步扫描磁盘占用、读取启动阶段与内存指标并写入 usage 快照日志。
pub(super) async fn handle_workspace_data_report(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.data_report")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    // 报告要读取启动日志，先刷出写线程队列避免漏掉最近一次启动。
    state.logger().flush();
    let log_root = state.logger().root().to_path_buf();
    let report_workspace = workspace_id.clone();
    let memory_snapshot = state.plugin_memory_snapshot();
    let report = tokio::task::spawn_blocking(move || {
        build_data_report(&runtime, &report_workspace, &log_root, &memory_snapshot)
    })
    .await
    .map_err(|error| {
        cogx_core::CogxError::internal(format!("data report task failed: {error}"))
    })??;
    // 占用快照写入 usage 日志；CogX 自身内存只留在响应里，不落盘。
    for plugin in &report.plugins {
        state.logger().log_usage(
            &workspace_id,
            &plugin.plugin_id,
            plugin.code_bytes,
            plugin.data_bytes,
            plugin.quota_bytes,
            plugin.last_write_at,
            plugin.memory_bytes,
        );
    }
    {
        let mut cache = state.workspace().data_cache_mut();
        cache.insert(workspace_id.clone(), report.clone());
    }
    Ok(json!({ "report": report }))
}

/// 扫描工作区残留数据（未收藏插件的存储、授权、配置与备份）。
pub(super) fn handle_workspace_residual_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.residual_list")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let report = build_residual_report(&runtime, &workspace_id)?;
    Ok(json!({ "report": report }))
}

/// 合并清理入口：按目标选择重置配置、删除数据、清除授权或清理全部残留。
pub(super) async fn handle_workspace_cleanup(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceCleanupParams = parse_params(params, "workspace.cleanup")?;
    if parsed.target == WorkspaceCleanupTarget::All {
        return handle_workspace_residual_cleanup_all(
            state,
            json!({ "workspace_id": parsed.workspace_id.as_str() }),
        )
        .await;
    }
    let plugin_id = parsed.plugin_id.ok_or_else(|| {
        CogxError::invalid_argument("plugin_id is required for workspace.cleanup")
    })?;
    let request = json!({
        "workspace_id": parsed.workspace_id.as_str(),
        "plugin_id": plugin_id.as_str(),
    });
    let result = match parsed.target {
        WorkspaceCleanupTarget::Config => handle_workspace_reset_config(state, request)?,
        WorkspaceCleanupTarget::Storage => handle_workspace_delete_storage(state, request)?,
        WorkspaceCleanupTarget::Auth => handle_workspace_clear_auth(state, request)?,
        WorkspaceCleanupTarget::All => unreachable!("all target handled above"),
    };
    Ok(json!({
        "freed_bytes": result["freed_bytes"],
        "plugin_count": 0,
    }))
}

/// 重置单个插件的配置文件（删除 `config/<plugin_id>.json`），并向运行中实例推送默认配置。
pub(super) fn handle_workspace_reset_config(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "workspace.reset_config")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let schema = runtime
        .scanned_plugin(&plugin_id)
        .map(|plugin| plugin.meta.config)
        .unwrap_or_else(|| json!({}));
    let previous = cogx_core::effective_config(&runtime.root, &plugin_id, &schema);
    let freed_bytes = cogx_core::clear_config(&runtime.root, &plugin_id)?;
    let config = cogx_core::effective_config(&runtime.root, &plugin_id, &schema);
    state.update_plugin_config(&workspace_id, &plugin_id, config.clone());
    let changes = cogx_core::runtime::state::plugin_config::changed_config_keys(&previous, &config);
    state.push_config_update(&workspace_id, &plugin_id, &config, &changes);
    if freed_bytes > 0 {
        state.logger().log_system(
            "info",
            Some(&workspace_id),
            Some(&plugin_id),
            "workspace.data",
            "CONFIG_RESET",
            Some(format!("freed_bytes={freed_bytes}").as_str()),
        );
    }
    Ok(json!({ "freed_bytes": freed_bytes }))
}

/// 清除单个 Weblet 插件按工作区隔离的站点数据 profile；先结束运行实例再清理。
pub(super) async fn handle_plugin_clear_site_data(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "plugin.clear_site_data")?;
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

/// 删除单个插件的存储目录（等于恢复出厂数据）；运行中的实例先结束。
pub(super) fn handle_workspace_delete_storage(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "workspace.delete_storage")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    state.terminate_plugin_instance(&workspace_id, &plugin_id);
    let freed_bytes = runtime.storage.reset(&plugin_id)?;
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        Some(&plugin_id),
        "workspace.data",
        "STORAGE_DELETED",
        Some(format!("freed_bytes={freed_bytes}").as_str()),
    );
    state.notify_plugins_changed(&workspace_id);
    Ok(json!({ "freed_bytes": freed_bytes }))
}

/// 清除单个插件的授权记录与配额设置（恢复未授权 + 默认配额）。
pub(super) fn handle_workspace_clear_auth(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "workspace.clear_auth")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let freed_bytes = runtime.permissions.clear_record(&plugin_id)?;
    state.update_plugin_auth(
        &workspace_id,
        &plugin_id,
        cogx_core::contract::AuthRecord::default(),
    );
    runtime
        .storage
        .set_quota(&plugin_id, DEFAULT_STORAGE_QUOTA_BYTES);
    if freed_bytes > 0 {
        state.logger().log_system(
            "info",
            Some(&workspace_id),
            Some(&plugin_id),
            "workspace.data",
            "AUTH_CLEARED",
            Some(format!("freed_bytes={freed_bytes}").as_str()),
        );
    }
    Ok(json!({ "freed_bytes": freed_bytes }))
}

/// 一键清理工作区全部残留数据（未收藏插件的存储、授权、配置与备份），并清理 Weblet 站点数据。
pub(super) async fn handle_workspace_residual_cleanup_all(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.residual_cleanup_all")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    runtime.rescan()?;
    let favorited: BTreeSet<PluginId> = runtime
        .entries_snapshot()
        .into_iter()
        .map(|entry| entry.plugin_id())
        .collect();
    let installed: BTreeSet<PluginId> = runtime.scanned_snapshot().keys().cloned().collect();
    let entries = scan_residuals(&runtime.root, &favorited, &installed)?;
    let outcome = cleanup_all_residuals(&runtime.root, &entries)?;
    // 同步内存服务：授权记录回默认、存储占用归零、运行实例结束；Weblet 附带清理站点数据。
    for entry in &entries {
        if entry.has_storage {
            state.terminate_plugin_instance(&workspace_id, &entry.plugin_id);
            runtime.storage.reset(&entry.plugin_id)?;
        }
        if entry.has_auth {
            state.update_plugin_auth(
                &workspace_id,
                &entry.plugin_id,
                cogx_core::contract::AuthRecord::default(),
            );
            runtime
                .storage
                .set_quota(&entry.plugin_id, DEFAULT_STORAGE_QUOTA_BYTES);
        }
        let is_weblet = runtime
            .scanned_plugin(&entry.plugin_id)
            .map(|plugin| plugin.meta.weblet.is_some())
            .unwrap_or(false);
        if is_weblet {
            state.terminate_plugin_instance(&workspace_id, &entry.plugin_id);
            if let Err(error) = remove_weblet_profile(state, &workspace_id, &entry.plugin_id).await
            {
                state.logger().log_system(
                    "warn",
                    Some(&workspace_id),
                    Some(&entry.plugin_id),
                    "workspace.data",
                    "SITE_DATA_CLEAR_FAILED",
                    Some(error.to_string().as_str()),
                );
            }
        }
    }
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        None,
        "workspace.data",
        "RESIDUAL_CLEANED",
        Some(
            format!(
                "plugins={} freed_bytes={}",
                outcome.plugin_count, outcome.freed_bytes
            )
            .as_str(),
        ),
    );
    state.notify_plugins_changed(&workspace_id);
    Ok(json!({
        "freed_bytes": outcome.freed_bytes,
        "plugin_count": outcome.plugin_count,
    }))
}

// 在阻塞线程中组装数据管理报告：收藏条目在前，未收藏的已安装插件在后。
fn build_data_report(
    runtime: &Arc<WorkspaceRuntime>,
    workspace_id: &WorkspaceId,
    log_root: &Path,
    memory: &HashMap<String, u64>,
) -> anyhow::Result<WorkspaceDataView> {
    runtime.rescan()?;
    let targets = runtime.ordered_targets();
    let mut plugins: Vec<PluginDataView> = Vec::new();
    let mut total_code_bytes: u64 = 0;
    let mut total_data_bytes: u64 = 0;
    for target in targets {
        let plugin_id = target.plugin_id;
        let code_dir = target.scanned.as_ref().map(|item| item.directory.clone());
        let title = match &target.scanned {
            Some(item) => title_or_name(&item.meta.title, &plugin_id),
            None => plugin_id.plugin_name()?.as_str().to_string(),
        };
        let stats = scan_plugin_disk_stats(&runtime.root, &plugin_id, code_dir.as_deref())?;
        let quota_mb = runtime.permissions.read_record(&plugin_id).quota_mb;
        let startup_phases = latest_startup_phases(log_root, workspace_id, &plugin_id)?;
        total_code_bytes = total_code_bytes.saturating_add(stats.code_bytes);
        total_data_bytes = total_data_bytes.saturating_add(stats.data_bytes);
        let source = plugin_id.source()?;
        let plugin_name = plugin_id.plugin_name()?;
        let domain = plugin_domain(&plugin_name, &source, workspace_id);
        plugins.push(PluginDataView {
            plugin_id,
            plugin_name,
            source,
            title,
            code_bytes: stats.code_bytes,
            data_bytes: stats.data_bytes,
            quota_bytes: quota_mb_to_bytes(quota_mb),
            last_write_at: stats.last_write_at,
            // 按实例内存估算平台拿不到或尚未采样时返回 null，界面上不显示假数字。
            memory_bytes: memory.get(&domain).copied(),
            startup_phases,
        });
    }
    plugins.sort_by(|left, right| {
        right
            .data_bytes
            .cmp(&left.data_bytes)
            .then_with(|| right.code_bytes.cmp(&left.code_bytes))
            .then_with(|| left.plugin_id.cmp(&right.plugin_id))
    });
    Ok(WorkspaceDataView {
        workspace_id: workspace_id.clone(),
        plugins,
        total_code_bytes,
        total_data_bytes,
        cogx_memory_bytes: current_process_memory_bytes(),
        collected_at: now_unix_ms(),
    })
}

// 标题为空时回退插件名。
fn title_or_name(title: &str, plugin_id: &PluginId) -> String {
    let trimmed = title.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    match plugin_id.plugin_name() {
        Ok(name) => name.as_str().to_string(),
        Err(_) => plugin_id.as_str().to_string(),
    }
}

// 组装残留数据报告：扫描结果按插件标识排序并汇总体积。
fn build_residual_report(
    runtime: &Arc<WorkspaceRuntime>,
    workspace_id: &WorkspaceId,
) -> anyhow::Result<ResidualReportView> {
    runtime.rescan()?;
    let favorited: BTreeSet<PluginId> = runtime
        .entries_snapshot()
        .into_iter()
        .map(|entry| entry.plugin_id())
        .collect();
    let installed: BTreeSet<PluginId> = runtime.scanned_snapshot().keys().cloned().collect();
    let entries = scan_residuals(&runtime.root, &favorited, &installed)?;
    let mut total_bytes: u64 = 0;
    for entry in &entries {
        total_bytes = total_bytes.saturating_add(entry.size_bytes);
    }
    Ok(ResidualReportView {
        workspace_id: workspace_id.clone(),
        entries,
        total_bytes,
        collected_at: now_unix_ms(),
    })
}
