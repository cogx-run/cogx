//! 工作区数据管理与清理的领域逻辑：占用报告、残留报告、单类清理与残留同步。
//!
//! 宿主适配层只负责解析入参、调用这里的方法并把结果包装成 JSON；所有规则与编排留在 Core。

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;

use crate::CogxError;
use crate::DEFAULT_STORAGE_QUOTA_BYTES;
use crate::ResidualCleanupOutcome;
use crate::TrashSnapshot;
use crate::contract::AuthRecord;
use crate::contract::ErrorCode;
use crate::contract::PluginId;
use crate::contract::PluginUsageView;
use crate::contract::ResidualEntryView;
use crate::contract::ResidualReportView;
use crate::contract::TrashEntryView;
use crate::contract::WorkspaceDataView;
use crate::contract::WorkspaceId;
use crate::logs::latest_startup_phases_by_plugin;
use crate::plugin_domain;
use crate::scan_plugin_disk_stats;
use crate::scan_residuals;
use crate::time::now_unix_ms;

use super::super::state::CoreRuntime;
use super::runtime::PluginTarget;

/// 在阻塞线程中组装数据管理报告：按数据占用、代码占用从大到小，最后按插件标识升序排序。
///
/// 目标列表与根目录由 Core 线程快照提供，本函数只做磁盘统计、排序与视图拼装。
pub fn build_data_report(
    root: &Path,
    targets: &[PluginTarget],
    workspace_id: &WorkspaceId,
    log_root: &Path,
    memory: &HashMap<String, u64>,
    cogx_memory_bytes: Option<u64>,
) -> anyhow::Result<WorkspaceDataView> {
    let mut plugins: Vec<PluginUsageView> = Vec::new();
    let startup_by_plugin = latest_startup_phases_by_plugin(log_root, workspace_id)?;
    for target in targets {
        let plugin_id = target.plugin_id.clone();
        let code_dir = target.scanned.as_ref().map(|item| item.directory.clone());
        let stats = scan_plugin_disk_stats(root, &plugin_id, code_dir.as_deref())?;
        let startup_phases = startup_by_plugin
            .get(&plugin_id)
            .cloned()
            .unwrap_or_default();
        let source = plugin_id.source()?;
        let plugin_name = plugin_id.plugin_name()?;
        let domain = plugin_domain(&plugin_name, &source, workspace_id);
        plugins.push(PluginUsageView {
            plugin_id,
            code_bytes: stats.code_bytes,
            data_bytes: stats.data_bytes,
            last_write_at: stats.last_write_at,
            // 按实例内存估算平台拿不到或尚未采样时返回 null，界面上不显示假数字。
            memory_bytes: memory.get(&domain).copied(),
            startup_phases,
        });
    }
    plugins.sort_by(|left, right| {
        if left.data_bytes != right.data_bytes {
            return right.data_bytes.cmp(&left.data_bytes);
        }
        if left.code_bytes != right.code_bytes {
            return right.code_bytes.cmp(&left.code_bytes);
        }
        left.plugin_id.as_str().cmp(right.plugin_id.as_str())
    });
    Ok(WorkspaceDataView {
        workspace_id: workspace_id.clone(),
        plugins,
        cogx_memory_bytes,
        collected_at: now_unix_ms(),
    })
}

/// 组装残留数据报告：根目录与添加到工作区/已安装集合由 Core 线程快照提供。
pub fn build_residual_report(
    root: &Path,
    added: &BTreeSet<PluginId>,
    installed: &BTreeSet<PluginId>,
    workspace_id: &WorkspaceId,
) -> anyhow::Result<ResidualReportView> {
    let scan = scan_residuals(root, added, installed)?;
    Ok(ResidualReportView {
        workspace_id: workspace_id.clone(),
        entries: scan.entries,
        theme_backups: scan.theme_backups,
        collected_at: now_unix_ms(),
    })
}

/// 数据报告快照：重扫工作区并取出根目录与插件目标，供阻塞线程做磁盘统计。
pub struct DataReportSnapshot {
    /// 工作区根目录。
    pub root: PathBuf,
    /// 添加到工作区在前、已安装在后的插件目标列表。
    pub targets: Vec<PluginTarget>,
}

/// 残留报告快照：重扫工作区并取出根目录、添加到工作区集合与已安装集合。
pub struct ResidualReportSnapshot {
    /// 工作区根目录。
    pub root: PathBuf,
    /// 已添加到工作区插件标识集合。
    pub added: BTreeSet<PluginId>,
    /// 已安装插件标识集合。
    pub installed: BTreeSet<PluginId>,
}

impl CoreRuntime {
    /// 取数据报告输入快照：在 Core 线程重扫工作区并复制目标列表。
    pub fn data_report_snapshot(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: Option<&PluginId>,
    ) -> anyhow::Result<DataReportSnapshot> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let mut targets = runtime.ordered_targets();
        if let Some(plugin_id) = plugin_id {
            targets.retain(|target| &target.plugin_id == plugin_id);
        }
        Ok(DataReportSnapshot {
            root: runtime.root().to_path_buf(),
            targets,
        })
    }

    /// 取残留报告输入快照：在 Core 线程重扫工作区并复制添加到工作区/已安装集合。
    pub fn residual_report_snapshot(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<ResidualReportSnapshot> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let added: BTreeSet<PluginId> = runtime
            .entries_snapshot()
            .into_iter()
            .filter(|entry| entry.added)
            .map(|entry| entry.plugin_id())
            .collect();
        let installed: BTreeSet<PluginId> = runtime.scanned_snapshot().keys().cloned().collect();
        Ok(ResidualReportSnapshot {
            root: runtime.root().to_path_buf(),
            added,
            installed,
        })
    }

    /// 判断工作区已安装插件是否为 Weblet；用于清理站点数据前的判定。
    pub fn plugin_is_weblet(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) -> bool {
        let Ok(runtime) = self.workspace_data_runtime(workspace_id) else {
            return false;
        };
        runtime
            .scanned_plugin(plugin_id)
            .map(|plugin| plugin.meta.weblet.is_some())
            .unwrap_or(false)
    }

    /// 读取工作区回收站快照：当前存在的条目与总占用。
    pub fn trash_snapshot(&self, workspace_id: &WorkspaceId) -> anyhow::Result<TrashSnapshot> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        Ok(runtime.trash().snapshot())
    }

    /// 把工作区里的文件或目录软删除到回收站。
    pub fn trash_soft_delete(
        &self,
        workspace_id: &WorkspaceId,
        path: &str,
        now_ms: i64,
    ) -> anyhow::Result<TrashEntryView> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.trash().soft_delete(path, now_ms)
    }

    /// 按原路径把回收站条目复原回工作区；原位置被占用时不覆盖。
    pub fn trash_restore(
        &self,
        workspace_id: &WorkspaceId,
        trash_name: &str,
    ) -> anyhow::Result<TrashEntryView> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.trash().restore(trash_name)
    }

    /// 彻底删除单个回收站条目；条目不存在返回 false。
    pub fn trash_purge(
        &self,
        workspace_id: &WorkspaceId,
        trash_name: &str,
    ) -> anyhow::Result<bool> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.trash().purge(trash_name)
    }

    /// 清空回收站并返回清理的条目数。
    pub fn trash_empty(&self, workspace_id: &WorkspaceId) -> anyhow::Result<u64> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.trash().empty()
    }

    /// 清理 Weblet 站点数据前的准备：重扫工作区、校验目标是 Weblet、结束实例并通知刷新。
    pub fn prepare_weblet_site_data_clear(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<()> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        if !self.plugin_is_weblet(workspace_id, plugin_id) {
            return Err(CogxError::new(ErrorCode::NotSupported, "plugin is not a weblet").into());
        }
        self.terminate_plugin_instance(workspace_id, plugin_id);
        self.notify_plugins_changed(workspace_id);
        Ok(())
    }

    /// 重置单个插件的配置文件并推送默认配置。
    pub fn reset_plugin_config(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<u64> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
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
        let runtime = self.workspace_data_runtime(workspace_id)?;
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
        let runtime = self.workspace_data_runtime(workspace_id)?;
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
    ) -> anyhow::Result<(Vec<ResidualEntryView>, ResidualCleanupOutcome)> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let snapshot = self.residual_report_snapshot(workspace_id)?;
        let scan = scan_residuals(&snapshot.root, &snapshot.added, &snapshot.installed)?;
        let entries = scan.entries;
        let theme_backups = scan.theme_backups;
        let outcome = crate::cleanup_all_residuals(&snapshot.root, &entries, &theme_backups)?;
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
                    "plugins={} theme_backups={} freed_bytes={}",
                    outcome.plugin_count, outcome.theme_backup_count, outcome.freed_bytes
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
