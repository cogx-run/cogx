//! 插件管理操作：克隆、默认形态、配置读写与私有插件删除。

use std::collections::BTreeSet;
use std::fs;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::BackupCleanupResult;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginBackupView;
use cogx_core::contract::PluginConfig;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginReadme;
use cogx_core::contract::PluginView;
use cogx_core::contract::SourceId;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::WorkspaceRecord;
use cogx_core::time::now_unix_ms;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;

impl ServerState {
    /// 克隆插件：复制源码并追号登记为新的本地插件，默认收藏且禁用。
    ///
    /// `copy_data` 为真时附加复制存储数据；授权、配置、窗口状态始终不继承。
    pub fn clone_plugin(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        copy_data: bool,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let import_guard = runtime
            .import_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        runtime.rescan()?;
        let source = plugin_id.source()?;
        if source.is_built_in() {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "built-in plugin cannot be cloned",
            )
            .into());
        }
        let scanned = match runtime.scanned_plugin(plugin_id) {
            Some(value) => value,
            None => return Err(CogxError::not_found("plugin is not installed").into()),
        };
        let mut taken: BTreeSet<String> = BTreeSet::new();
        for (_, item) in runtime.scanned_snapshot() {
            taken.insert(item.plugin_name.as_str().to_string());
        }
        for entry in runtime.entries_snapshot() {
            taken.insert(entry.plugin_name.as_str().to_string());
        }
        let storage_root = runtime
            .root
            .join(cogx_core::workspace::COGX_DIR_NAME)
            .join("storage");
        let cloned = cogx_core::clone_plugin(
            plugin_id,
            &scanned.directory,
            &runtime.plugins_root,
            &storage_root,
            &taken,
            copy_data,
        )?;
        let new_source = SourceId::local();
        let new_plugin_id = PluginId::from_parts(&new_source, &cloned.plugin_name);
        let record_result = {
            let mut store = runtime
                .store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.add_favorite(new_source, cloned.plugin_name.clone())
        };
        if let Err(error) = record_result {
            let _ = std::fs::remove_dir_all(&cloned.directory);
            if let Some(directory) = &cloned.storage_directory {
                let _ = std::fs::remove_dir_all(directory);
            }
            return Err(error);
        }
        runtime.rescan()?;
        runtime.storage.initialize_usage(&new_plugin_id)?;
        let view = self.plugin_view(workspace_id, &new_plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(&new_plugin_id),
            "plugin.manage",
            "CLONED",
            Some(format!("from={plugin_id} copy_data={copy_data}").as_str()),
        );
        drop(import_guard);
        Ok(view)
    }

    /// 设置插件是否随工作区启动自动打开；写盘后通知前端刷新。
    pub fn set_plugin_open_with_workspace(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        open_with_workspace: bool,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        {
            let mut store = runtime
                .store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.set_open_with_workspace(plugin_id, open_with_workspace)?;
        }
        let view = self.plugin_view(workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.manage",
            "OPEN_WITH_WORKSPACE_UPDATED",
            Some(format!("open_with_workspace={open_with_workspace}").as_str()),
        );
        Ok(view)
    }

    /// 设置用户覆盖的默认运行形态；Weblet 只允许 solo。
    pub fn set_plugin_default_mode(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        mode: Option<PluginMode>,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        runtime.rescan()?;
        let scanned = match runtime.scanned_plugin(plugin_id) {
            Some(value) => value,
            None => return Err(CogxError::not_found("plugin is not installed").into()),
        };
        if scanned.meta.weblet.is_some() && mode == Some(PluginMode::Dock) {
            return Err(CogxError::invalid_argument("weblet plugin can only run as solo").into());
        }
        {
            let mut store = runtime
                .store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.set_default_mode(plugin_id, mode)?;
        }
        let mode_text = match mode {
            Some(PluginMode::Dock) => "dock",
            Some(PluginMode::Solo) => "solo",
            None => "auto",
        };
        let view = self.plugin_view(workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.manage",
            "DEFAULT_MODE_UPDATED",
            Some(format!("mode={mode_text}").as_str()),
        );
        Ok(view)
    }

    /// 读取插件配置的生效值与 schema 定义。
    pub fn plugin_config(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<(PluginConfig, Value)> {
        let runtime = self.workspace_runtime(workspace_id)?;
        runtime.rescan()?;
        let schema = runtime
            .scanned_plugin(plugin_id)
            .map(|plugin| plugin.meta.config)
            .unwrap_or_else(|| json!({}));
        let config = self.effective_plugin_config(workspace_id, plugin_id, &schema);
        Ok((config, schema))
    }

    /// 保存插件配置：按 schema 校验归一化、原子写盘并推送运行中实例。
    pub fn save_plugin_config(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        values: &PluginConfig,
    ) -> anyhow::Result<PluginConfig> {
        let runtime = self.workspace_runtime(workspace_id)?;
        runtime.rescan()?;
        let scanned = match runtime.scanned_plugin(plugin_id) {
            Some(value) => value,
            None => return Err(CogxError::not_found("plugin is not installed").into()),
        };
        let previous = cogx_core::effective_config(&runtime.root, plugin_id, &scanned.meta.config);
        let saved = cogx_core::save_config(&runtime.root, plugin_id, &scanned.meta.config, values)?;
        self.update_plugin_config(workspace_id, plugin_id, saved.clone());
        let changes = crate::state::plugin_config::changed_config_keys(&previous, &saved);
        self.push_config_update(workspace_id, plugin_id, &saved, &changes);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.config",
            "UPDATED",
            None,
        );
        Ok(saved)
    }

    /// 读取插件说明书原文；未安装或未声明时返回 None。
    pub fn plugin_readme(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<Option<PluginReadme>> {
        let runtime = self.workspace_runtime(workspace_id)?;
        runtime.rescan()?;
        Ok(runtime
            .scanned_plugin(plugin_id)
            .and_then(|item| item.readme))
    }

    /// 取私有插件的源码目录；非私有插件拒绝。
    pub fn plugin_source_directory(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<std::path::PathBuf> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let source = plugin_id.source()?;
        if !source.is_local() {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "only private plugins expose a source directory",
            )
            .into());
        }
        runtime.rescan()?;
        match runtime.scanned_plugin(plugin_id) {
            Some(scanned) => Ok(scanned.directory),
            None => Err(CogxError::not_found("plugin is not installed").into()),
        }
    }

    /// 删除私有插件：先快照到 `backups/`，再删源码与清单条目；数据、配置与授权保留。
    pub fn delete_plugin(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<()> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let source = plugin_id.source()?;
        if !source.is_local() {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "only private plugins can be deleted",
            )
            .into());
        }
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
                "plugin is running and cannot be deleted",
            )
            .into());
        }
        runtime.rescan()?;
        let scanned = match runtime.scanned_plugin(plugin_id) {
            Some(value) => value,
            None => return Err(CogxError::not_found("plugin is not installed").into()),
        };
        if !scanned.directory.starts_with(&runtime.plugins_root) {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "plugin source is outside workspace plugins directory",
            )
            .into());
        }
        let backup_root = runtime
            .root
            .join(cogx_core::workspace::COGX_DIR_NAME)
            .join("backups")
            .join(plugin_id.as_str());
        let snapshot = cogx_core::plugin::backup::snapshot_plugin_source(
            &backup_root,
            &scanned.directory,
            now_unix_ms(),
            &scanned.meta.version,
        )?;
        fs::remove_dir_all(&scanned.directory).map_err(|error| {
            CogxError::internal(format!(
                "failed to remove plugin directory {}: {error}",
                scanned.directory.display()
            ))
        })?;
        {
            let mut store = runtime
                .store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.remove_entry(plugin_id)?;
        }
        runtime.rescan()?;
        self.remove_site_profiles(workspace_id, std::slice::from_ref(plugin_id));
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.delete",
            "DELETED",
            Some(format!("backup={}", snapshot.name).as_str()),
        );
        self.notify_plugins_changed(workspace_id);
        Ok(())
    }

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
