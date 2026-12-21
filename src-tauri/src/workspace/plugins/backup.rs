use std::fs;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::BackupCleanupResult;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginBackupView;
use cogx_core::contract::PluginId;
use cogx_core::contract::SourceId;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::WorkspaceRecord;
use cogx_core::time::now_unix_ms;

use crate::state::ServerState;

impl ServerState {
    /// 列出备份快照：可按工作区与插件过滤，直接读取已登记工作区的 backups 目录。
    pub fn list_plugin_backups(
        &self,
        workspace_filter: Option<&WorkspaceId>,
        plugin_filter: Option<&PluginId>,
    ) -> anyhow::Result<Vec<PluginBackupView>> {
        let records = self.workspace.registry().records().to_vec();
        if let Some(filter) = workspace_filter
            && !records.iter().any(|item| &item.workspace_id == filter)
        {
            return Err(
                CogxError::not_found(format!("workspace not found: {}", filter.as_str())).into(),
            );
        }
        let running_plugins: Vec<(WorkspaceId, PluginId)> = {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut items: Vec<(WorkspaceId, PluginId)> = Vec::new();
            for entry in tokens.plugin_instances() {
                if let (Some(workspace_id), Some(plugin_id)) =
                    (entry.workspace_id.clone(), entry.plugin_id())
                {
                    items.push((workspace_id, plugin_id));
                }
            }
            items
        };
        let mut views: Vec<PluginBackupView> = Vec::new();
        for record in &records {
            if let Some(filter) = workspace_filter
                && &record.workspace_id != filter
            {
                continue;
            }
            let backups_root = std::path::Path::new(&record.path)
                .join(cogx_core::workspace::COGX_DIR_NAME)
                .join("backups");
            let entries = match fs::read_dir(&backups_root) {
                Ok(value) => value,
                Err(_) => continue,
            };
            let mut plugin_dirs: Vec<(PluginId, std::path::PathBuf)> = Vec::new();
            for entry in entries {
                let entry = match entry {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let file_type = match entry.file_type() {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                if !file_type.is_dir() {
                    continue;
                }
                let name = match entry.file_name().to_str() {
                    Some(value) => value.to_string(),
                    None => continue,
                };
                let plugin_id = match PluginId::parse(&name) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                if let Some(filter) = plugin_filter
                    && &plugin_id != filter
                {
                    continue;
                }
                plugin_dirs.push((plugin_id, entry.path()));
            }
            plugin_dirs.sort_by(|left, right| left.0.cmp(&right.0));
            for (plugin_id, directory) in plugin_dirs {
                let plugin_running = running_plugins
                    .iter()
                    .any(|(ws, pid)| ws == &record.workspace_id && pid == &plugin_id);
                for backup in cogx_core::plugin::backup::list_backups(&directory) {
                    views.push(PluginBackupView {
                        workspace_id: record.workspace_id.clone(),
                        plugin_id: plugin_id.clone(),
                        name: backup.name,
                        timestamp_ms: backup.timestamp_ms,
                        version: backup.version,
                        size_bytes: backup.size_bytes,
                        plugin_running,
                    });
                }
            }
        }
        Ok(views)
    }

    /// 回退插件源码到指定备份快照：运行中拒绝；当前有源码时先快照当前版本再替换。
    pub fn restore_plugin_backup(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        name: &str,
    ) -> anyhow::Result<()> {
        let source = plugin_id.source()?;
        if !source.is_local() {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "only private plugins can restore backups",
            )
            .into());
        }
        let plugin_name = plugin_id.plugin_name()?;
        cogx_core::plugin::backup::validate_backup_name(name)?;
        let record = self.registered_workspace_record(workspace_id)?;
        let running = {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            tokens.find_plugin(workspace_id, plugin_id).is_some()
        };
        if running {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "plugin is running and cannot restore backups",
            )
            .into());
        }
        let existing_runtime = {
            let workspaces = self.workspace.runtimes();
            workspaces.get(workspace_id).cloned()
        };
        let runtime = match existing_runtime {
            Some(runtime) => runtime,
            None => crate::workspace::WorkspaceRuntime::load(
                record,
                Arc::clone(&self.mount_sources),
                self.built_in_root.clone(),
            )?,
        };
        let backup_root = runtime
            .root
            .join(cogx_core::workspace::COGX_DIR_NAME)
            .join("backups")
            .join(plugin_id.as_str());
        let backup_path = backup_root.join(name);
        let backup_exists = match fs::symlink_metadata(&backup_path) {
            Ok(metadata) => metadata.is_dir(),
            Err(_) => false,
        };
        if !backup_exists {
            return Err(CogxError::not_found(format!("backup not found: {name}")).into());
        }
        runtime.rescan()?;
        let target_dir = match runtime.scanned_plugin(plugin_id) {
            Some(scanned) => {
                if !scanned.directory.starts_with(&runtime.plugins_root) {
                    return Err(CogxError::new(
                        ErrorCode::NotSupported,
                        "plugin source is outside workspace plugins directory",
                    )
                    .into());
                }
                // 回退前先给当前版本留一份快照，避免覆盖现场。
                cogx_core::plugin::backup::snapshot_plugin_source(
                    &backup_root,
                    &scanned.directory,
                    now_unix_ms(),
                    &scanned.meta.version,
                )?;
                scanned.directory
            }
            None => runtime.plugins_root.join(plugin_name.as_str()),
        };
        cogx_core::plugin::backup::restore_backup_source(&backup_root, name, &target_dir)?;
        {
            let mut store = runtime
                .store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if store.entry(plugin_id).is_none() {
                store.add_favorite(SourceId::local(), plugin_name)?;
            }
        }
        runtime.rescan()?;
        runtime.storage.initialize_usage(plugin_id)?;
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.restore_backup",
            "RESTORED",
            Some(format!("backup={name}").as_str()),
        );
        self.notify_plugins_changed(workspace_id);
        Ok(())
    }

    /// 清理插件旧备份：按保留条数或天数删除，返回删除数量与释放字节。
    pub fn cleanup_plugin_backups(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        keep_count: Option<u32>,
        older_than_days: Option<u32>,
    ) -> anyhow::Result<BackupCleanupResult> {
        let source = plugin_id.source()?;
        if !source.is_local() {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "only private plugins have backups",
            )
            .into());
        }
        let record = self.registered_workspace_record(workspace_id)?;
        let backup_root = std::path::Path::new(&record.path)
            .join(cogx_core::workspace::COGX_DIR_NAME)
            .join("backups")
            .join(plugin_id.as_str());
        let result = cogx_core::plugin::backup::cleanup_backups(
            &backup_root,
            keep_count,
            older_than_days,
            now_unix_ms(),
        )?;
        if result.deleted_backups > 0 {
            self.logger.log_system(
                "info",
                Some(workspace_id),
                Some(plugin_id),
                "plugin.cleanup_backups",
                "CLEANED",
                Some(
                    format!(
                        "deleted={} freed_bytes={}",
                        result.deleted_backups, result.freed_bytes
                    )
                    .as_str(),
                ),
            );
        }
        Ok(result)
    }

    // 按短 ID 读取已登记工作区记录；未登记返回 NOT_FOUND。
    fn registered_workspace_record(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<WorkspaceRecord> {
        let registry = self.workspace.registry();
        match registry
            .records()
            .iter()
            .find(|item| &item.workspace_id == workspace_id)
        {
            Some(record) => Ok(record.clone()),
            None => Err(CogxError::not_found(format!(
                "workspace not found: {}",
                workspace_id.as_str()
            ))
            .into()),
        }
    }
}
