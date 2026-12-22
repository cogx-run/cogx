//! 工作区数据管理与清理的领域逻辑：占用报告、残留报告、单类清理与残留同步。
//!
//! 宿主适配层只负责解析入参、调用这里的方法并把结果包装成 JSON；所有规则与编排留在 Core。

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use crate::CogxError;
use crate::DEFAULT_STORAGE_QUOTA_BYTES;
use crate::ResidualCleanupOutcome;
use crate::contract::AuthRecord;
use crate::contract::PluginDataView;
use crate::contract::PluginId;
use crate::contract::ResidualEntryView;
use crate::contract::ResidualReportView;
use crate::contract::WorkspaceDataView;
use crate::contract::WorkspaceId;
use crate::latest_startup_phases;
use crate::plugin_domain;
use crate::quota_mb_to_bytes;
use crate::scan_plugin_disk_stats;
use crate::scan_residuals;
use crate::time::now_unix_ms;

use super::super::state::CoreRuntime;
use super::WorkspaceRuntime;

/// 在阻塞线程中组装数据管理报告：收藏条目在前，未收藏的已安装插件在后。
pub fn build_data_report(
    runtime: &Arc<WorkspaceRuntime>,
    workspace_id: &WorkspaceId,
    log_root: &Path,
    memory: &HashMap<String, u64>,
    cogx_memory_bytes: Option<u64>,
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
        let stats = scan_plugin_disk_stats(runtime.root(), &plugin_id, code_dir.as_deref())?;
        let quota_mb = runtime.permissions().read_record(&plugin_id).quota_mb;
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
        cogx_memory_bytes,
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

/// 组装残留数据报告：扫描结果按插件标识排序并汇总体积。
pub fn build_residual_report(
    runtime: &Arc<WorkspaceRuntime>,
    workspace_id: &WorkspaceId,
) -> anyhow::Result<ResidualReportView> {
    let entries = scan_residual_entries(runtime)?;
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

// 重新扫描后收集收藏与已安装集合，再扫描残留条目。
fn scan_residual_entries(
    runtime: &Arc<WorkspaceRuntime>,
) -> anyhow::Result<Vec<ResidualEntryView>> {
    runtime.rescan()?;
    let favorited: BTreeSet<PluginId> = runtime
        .entries_snapshot()
        .into_iter()
        .map(|entry| entry.plugin_id())
        .collect();
    let installed: BTreeSet<PluginId> = runtime.scanned_snapshot().keys().cloned().collect();
    scan_residuals(runtime.root(), &favorited, &installed)
}

impl CoreRuntime {
    /// 重置单个插件的配置文件并推送默认配置。
    pub fn reset_plugin_config(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<u64> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let schema = runtime
            .scanned_plugin(plugin_id)
            .map(|plugin| plugin.meta.config)
            .unwrap_or_else(|| serde_json::json!({}));
        let previous = crate::effective_config(runtime.root(), plugin_id, &schema);
        let freed_bytes = crate::clear_config(runtime.root(), plugin_id)?;
        let config = crate::effective_config(runtime.root(), plugin_id, &schema);
        self.update_plugin_config(workspace_id, plugin_id, config.clone());
        let changes = crate::runtime::state::plugin_config::changed_config_keys(&previous, &config);
        self.push_config_update(workspace_id, plugin_id, &config, &changes);
        if freed_bytes > 0 {
            self.logger().log_system(
                "info",
                Some(workspace_id),
                Some(plugin_id),
                "workspace.data",
                "CONFIG_RESET",
                Some(format!("freed_bytes={freed_bytes}").as_str()),
            );
        }
        Ok(freed_bytes)
    }

    /// 删除单个插件的存储目录（恢复出厂数据）；运行中的实例先结束。
    pub fn delete_plugin_storage(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<u64> {
        let runtime = self.workspace_runtime(workspace_id)?;
        self.terminate_plugin_instance(workspace_id, plugin_id);
        let freed_bytes = runtime.storage().reset(plugin_id)?;
        self.logger().log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "workspace.data",
            "STORAGE_DELETED",
            Some(format!("freed_bytes={freed_bytes}").as_str()),
        );
        self.notify_plugins_changed(workspace_id);
        Ok(freed_bytes)
    }

    /// 清除单个插件的授权记录与配额设置（恢复未授权 + 默认配额）。
    pub fn clear_plugin_auth(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<u64> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let freed_bytes = runtime.permissions().clear_record(plugin_id)?;
        self.update_plugin_auth(workspace_id, plugin_id, AuthRecord::default());
        runtime
            .storage()
            .set_quota(plugin_id, DEFAULT_STORAGE_QUOTA_BYTES);
        if freed_bytes > 0 {
            self.logger().log_system(
                "info",
                Some(workspace_id),
                Some(plugin_id),
                "workspace.data",
                "AUTH_CLEARED",
                Some(format!("freed_bytes={freed_bytes}").as_str()),
            );
        }
        Ok(freed_bytes)
    }

    /// 清理工作区全部残留数据并同步内存服务；返回被清理的条目供宿主清理 Weblet 站点数据。
    pub fn cleanup_residuals(
        &self,
        workspace_id: &WorkspaceId,
        runtime: &Arc<WorkspaceRuntime>,
    ) -> anyhow::Result<(Vec<ResidualEntryView>, ResidualCleanupOutcome)> {
        let entries = scan_residual_entries(runtime)?;
        let outcome = crate::cleanup_all_residuals(runtime.root(), &entries)?;
        // 同步内存服务：授权记录回默认、存储占用归零、运行实例结束。
        for entry in &entries {
            if entry.has_storage {
                self.terminate_plugin_instance(workspace_id, &entry.plugin_id);
                runtime.storage().reset(&entry.plugin_id)?;
            }
            if entry.has_auth {
                self.update_plugin_auth(workspace_id, &entry.plugin_id, AuthRecord::default());
                runtime
                    .storage()
                    .set_quota(&entry.plugin_id, DEFAULT_STORAGE_QUOTA_BYTES);
            }
        }
        self.logger().log_system(
            "info",
            Some(workspace_id),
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
        self.notify_plugins_changed(workspace_id);
        Ok((entries, outcome))
    }

    /// 校验配额入参是否落在 u32 范围内。
    pub fn parse_quota_mb(quota_mb: u64) -> anyhow::Result<u32> {
        u32::try_from(quota_mb)
            .map_err(|_| CogxError::invalid_argument("quota_mb is out of range").into())
    }
}
