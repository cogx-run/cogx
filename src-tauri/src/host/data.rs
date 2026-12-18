// 宿主数据管理 API：插件占用与指标报告、残留数据扫描、单类清理与一键清理。

use std::collections::BTreeSet;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use cogx_core::DEFAULT_STORAGE_QUOTA_BYTES;
use cogx_core::cleanup_all_residuals;
use cogx_core::contract::PluginDataView;
use cogx_core::contract::PluginId;
use cogx_core::contract::ResidualReportView;
use cogx_core::contract::WorkspaceDataView;
use cogx_core::contract::WorkspaceId;
use cogx_core::latest_startup_phases;
use cogx_core::quota_mb_to_bytes;
use cogx_core::scan_plugin_disk_stats;
use cogx_core::scan_residuals;
use cogx_core::time::now_unix_ms;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::metrics::current_process_memory_bytes;
use crate::state::ServerState;
use crate::workspace::WorkspaceRuntime;

/// 只携带工作区短 ID 的入参。
#[derive(Debug, Deserialize)]
struct WorkspaceParams {
    workspace_id: String,
}

/// 携带工作区与插件标识的入参。
#[derive(Debug, Deserialize)]
struct WorkspacePluginParams {
    workspace_id: String,
    plugin_id: String,
}

/// 生成工作区数据管理报告：异步扫描磁盘占用、读取启动阶段与内存指标并写入 usage 快照日志。
pub(super) async fn handle_workspace_data_report(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "workspace.data_report")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let log_root = state.logger.root().to_path_buf();
    let report_workspace = workspace_id.clone();
    let report = tokio::task::spawn_blocking(move || {
        build_data_report(&runtime, &report_workspace, &log_root)
    })
    .await
    .map_err(|error| {
        cogx_core::CogxError::internal(format!("data report task failed: {error}"))
    })??;
    // 占用快照写入 usage 日志；CogX 自身内存只留在响应里，不落盘。
    for plugin in &report.plugins {
        state.logger.log_usage(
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
        let mut cache = match state.data_cache.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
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

/// 重置单个插件的配置文件（删除 `config/<plugin_id>.json`）。
pub(super) fn handle_workspace_reset_config(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "workspace.reset_config")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let freed_bytes = cogx_core::clear_config(&runtime.root, &plugin_id)?;
    if freed_bytes > 0 {
        state.logger.log_system(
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

/// 删除单个插件的存储目录（等于恢复出厂数据）；运行中的实例先结束。
pub(super) fn handle_workspace_delete_storage(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "workspace.delete_storage")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    state.terminate_plugin_instance(&workspace_id, &plugin_id);
    let freed_bytes = runtime.storage.reset(&plugin_id)?;
    state.logger.log_system(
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
    let freed_bytes = cogx_core::clear_auth(&runtime.root, &plugin_id)?;
    let removed = runtime.permissions.clear(&plugin_id)?;
    runtime
        .storage
        .set_quota(&plugin_id, DEFAULT_STORAGE_QUOTA_BYTES);
    if freed_bytes > 0 || removed {
        state.logger.log_system(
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

/// 一键清理工作区全部残留数据（未收藏插件的存储、授权、配置与备份）。
pub(super) fn handle_workspace_residual_cleanup_all(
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
    let outcome = cleanup_all_residuals(&runtime.root, &favorited, &installed)?;
    // 同步内存服务：授权记录移除、存储占用归零、运行实例结束。
    for entry in &entries {
        if entry.has_storage {
            state.terminate_plugin_instance(&workspace_id, &entry.plugin_id);
            runtime.storage.reset(&entry.plugin_id)?;
        }
        if entry.has_auth {
            runtime.permissions.clear(&entry.plugin_id)?;
            runtime
                .storage
                .set_quota(&entry.plugin_id, DEFAULT_STORAGE_QUOTA_BYTES);
        }
    }
    state.logger.log_system(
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

// 解析只带 workspace_id 的入参。
fn parse_workspace_id(params: Value, method: &str) -> anyhow::Result<WorkspaceId> {
    let parsed: WorkspaceParams = parse_params(params, method)?;
    WorkspaceId::parse(&parsed.workspace_id)
}

// 解析工作区与插件标识。
fn parse_workspace_plugin(params: Value, method: &str) -> anyhow::Result<(WorkspaceId, PluginId)> {
    let parsed: WorkspacePluginParams = parse_params(params, method)?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugin_id = PluginId::parse(&parsed.plugin_id)?;
    Ok((workspace_id, plugin_id))
}

// 在阻塞线程中组装数据管理报告：收藏条目在前，未收藏的已安装插件在后。
fn build_data_report(
    runtime: &Arc<WorkspaceRuntime>,
    workspace_id: &WorkspaceId,
    log_root: &Path,
) -> anyhow::Result<WorkspaceDataView> {
    runtime.rescan()?;
    let entries = runtime.entries_snapshot();
    let scanned = runtime.scanned_snapshot();
    let mut targets: Vec<(PluginId, Option<PathBuf>, String)> = Vec::new();
    let mut seen: HashSet<PluginId> = HashSet::new();
    for entry in &entries {
        let plugin_id = entry.plugin_id();
        if !seen.insert(plugin_id.clone()) {
            continue;
        }
        let scanned_plugin = scanned.get(&plugin_id);
        let code_dir = scanned_plugin.map(|item| item.directory.clone());
        let title = match scanned_plugin {
            Some(item) => title_or_name(&item.meta.title, &plugin_id),
            None => plugin_id.plugin_name()?.as_str().to_string(),
        };
        targets.push((plugin_id, code_dir, title));
    }
    let mut extras: Vec<PluginId> = Vec::new();
    for plugin_id in scanned.keys() {
        if !seen.contains(plugin_id) {
            extras.push(plugin_id.clone());
        }
    }
    extras.sort();
    for plugin_id in extras {
        let Some(scanned_plugin) = scanned.get(&plugin_id) else {
            continue;
        };
        targets.push((
            plugin_id.clone(),
            Some(scanned_plugin.directory.clone()),
            title_or_name(&scanned_plugin.meta.title, &plugin_id),
        ));
    }

    let mut plugins: Vec<PluginDataView> = Vec::new();
    let mut total_code_bytes: u64 = 0;
    let mut total_data_bytes: u64 = 0;
    for (plugin_id, code_dir, title) in targets {
        let stats = scan_plugin_disk_stats(&runtime.root, &plugin_id, code_dir.as_deref())?;
        let quota_mb = runtime.permissions.record(&plugin_id).quota_mb;
        let startup_phases = latest_startup_phases(log_root, workspace_id, &plugin_id)?;
        total_code_bytes = total_code_bytes.saturating_add(stats.code_bytes);
        total_data_bytes = total_data_bytes.saturating_add(stats.data_bytes);
        let source = plugin_id.source()?;
        let plugin_name = plugin_id.plugin_name()?;
        plugins.push(PluginDataView {
            plugin_id,
            plugin_name,
            source,
            title,
            code_bytes: stats.code_bytes,
            data_bytes: stats.data_bytes,
            quota_bytes: quota_mb_to_bytes(quota_mb),
            last_write_at: stats.last_write_at,
            // 按实例内存估算平台拿不到时返回 null，界面上不显示假数字。
            memory_bytes: None,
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
