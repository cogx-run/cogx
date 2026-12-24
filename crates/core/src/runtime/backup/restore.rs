// 备份回退与清理：插件源码按工作区恢复，主题快照按工作区或全局作用域写回。

use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

use crate::CogxError;
use crate::contract::BackupCleanupResult;
use crate::contract::BackupKind;
use crate::contract::ErrorCode;
use crate::contract::PluginId;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::plugin::backup::cleanup_backups;
use crate::plugin::backup::restore_backup_source;
use crate::plugin::backup::snapshot_source;
use crate::plugin::backup::validate_backup_name;
use crate::runtime::backup::is_real_directory;
use crate::runtime::state::CoreRuntime;
use crate::runtime::workspace::WorkspaceRuntime;
use crate::theme::meta::parse_theme_id;
use crate::theme::meta::parse_theme_meta;
use crate::theme::validate_theme_id;
use crate::time::now_unix_ms;
use crate::workspace::COGX_DIR_NAME;
use crate::workspace::read_workspace_meta;

impl CoreRuntime {
    /// 回退备份到指定目标：插件备份需工作区且目标未运行；主题备份按作用域写回主题目录。
    pub fn restore_backup(
        self: &Arc<Self>,
        kind: BackupKind,
        workspace_id: Option<&WorkspaceId>,
        target_id: &str,
        name: &str,
    ) -> anyhow::Result<()> {
        match kind {
            BackupKind::Plugin => {
                let workspace_id = workspace_id.ok_or_else(|| {
                    CogxError::invalid_argument("workspace_id is required for plugin backup")
                })?;
                let plugin_id = PluginId::parse(target_id)?;
                self.restore_plugin_backup(workspace_id, &plugin_id, name)
            }
            BackupKind::Theme => self.restore_theme_backup(workspace_id, target_id, name),
        }
    }

    /// 清理旧备份：插件备份需工作区；主题备份按工作区或全局作用域清理。
    pub fn cleanup_backups(
        &self,
        kind: BackupKind,
        workspace_id: Option<&WorkspaceId>,
        target_id: &str,
        keep_count: Option<u32>,
        older_than_days: Option<u32>,
    ) -> anyhow::Result<BackupCleanupResult> {
        match kind {
            BackupKind::Plugin => {
                let workspace_id = workspace_id.ok_or_else(|| {
                    CogxError::invalid_argument("workspace_id is required for plugin backup")
                })?;
                let plugin_id = PluginId::parse(target_id)?;
                self.cleanup_plugin_backups(workspace_id, &plugin_id, keep_count, older_than_days)
            }
            BackupKind::Theme => {
                self.cleanup_theme_backups(workspace_id, target_id, keep_count, older_than_days)
            }
        }
    }

    // 回退插件源码到指定备份快照：运行中拒绝；当前有源码时先快照当前版本再替换。
    fn restore_plugin_backup(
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
        validate_backup_name(name)?;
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
            None => WorkspaceRuntime::load(
                record,
                Arc::clone(&self.mount_sources),
                self.built_in_root.clone(),
            )?,
        };
        let backup_root = runtime
            .root
            .join(COGX_DIR_NAME)
            .join("backups")
            .join("plugins")
            .join(plugin_id.as_str());
        let backup_path = backup_root.join(name);
        if !is_real_directory(&backup_path) {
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
                snapshot_source(
                    &backup_root,
                    &scanned.directory,
                    now_unix_ms(),
                    &scanned.meta.version,
                )?;
                scanned.directory
            }
            None => runtime.plugins_root.join(plugin_name.as_str()),
        };
        restore_backup_source(&backup_root, name, &target_dir)?;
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

    // 回退主题快照：工作区作用域只接受工作区私有主题，全局作用域写回全局主题目录。
    fn restore_theme_backup(
        &self,
        workspace_id: Option<&WorkspaceId>,
        theme_id: &str,
        name: &str,
    ) -> anyhow::Result<()> {
        validate_theme_id(theme_id)?;
        let (source, theme_name) = parse_theme_id(theme_id)?;
        if source.is_built_in() {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "built-in theme cannot restore backups",
            )
            .into());
        }
        validate_backup_name(name)?;
        let (backup_root, target_dir, current_theme) = match workspace_id {
            Some(id) => {
                if !source.is_local() {
                    return Err(CogxError::new(
                        ErrorCode::NotSupported,
                        "only workspace themes can be restored from workspace",
                    )
                    .into());
                }
                let record = self.registered_workspace_record(id)?;
                let root = PathBuf::from(&record.path);
                let backup_root = root
                    .join(COGX_DIR_NAME)
                    .join("backups")
                    .join("themes")
                    .join(theme_id);
                let target_dir = root
                    .join(COGX_DIR_NAME)
                    .join("themes")
                    .join(theme_name.as_str());
                let current = read_workspace_meta(&root).preferences.theme;
                (backup_root, target_dir, Some((id.clone(), current)))
            }
            None => {
                let global_root = self
                    .global_root()
                    .ok_or_else(|| CogxError::internal("global root is unavailable"))?;
                let backup_root = global_root.join("backups").join("themes").join(theme_id);
                let target_dir = global_root.join("themes").join(theme_id);
                (backup_root, target_dir, None)
            }
        };
        let backup_path = backup_root.join(name);
        if !is_real_directory(&backup_path) {
            return Err(CogxError::not_found(format!("backup not found: {name}")).into());
        }
        if is_real_directory(&target_dir) {
            let version = theme_directory_version(&target_dir, theme_name.as_str());
            snapshot_source(&backup_root, &target_dir, now_unix_ms(), &version)?;
        }
        restore_backup_source(&backup_root, name, &target_dir)?;
        let detail = format!("theme={theme_id} backup={name}");
        match current_theme {
            Some((workspace_id, theme)) => {
                self.logger.log_system(
                    "info",
                    Some(&workspace_id),
                    None,
                    "theme.restore_backup",
                    "RESTORED",
                    Some(detail.as_str()),
                );
                self.broadcast_host_event(
                    "theme-changed",
                    serde_json::json!({ "workspace_id": workspace_id.as_str(), "theme": theme }),
                );
                self.event_sink.push_theme_change(self, Some(&workspace_id));
            }
            None => {
                self.logger.log_system(
                    "info",
                    None,
                    None,
                    "theme.restore_backup",
                    "RESTORED",
                    Some(detail.as_str()),
                );
                let theme = self.settings.get().theme;
                self.broadcast_host_event(
                    "theme-changed",
                    serde_json::json!({ "workspace_id": null, "theme": theme }),
                );
                self.event_sink.push_theme_change(self, None);
            }
        }
        Ok(())
    }

    // 清理插件旧备份：按保留条数或天数删除，返回删除数量与释放字节。
    fn cleanup_plugin_backups(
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
        let backup_root = PathBuf::from(&record.path)
            .join(COGX_DIR_NAME)
            .join("backups")
            .join("plugins")
            .join(plugin_id.as_str());
        let result = cleanup_backups(&backup_root, keep_count, older_than_days, now_unix_ms())?;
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

    // 清理主题旧备份：工作区作用域只接受工作区私有主题，全局作用域按全局目录清理。
    fn cleanup_theme_backups(
        &self,
        workspace_id: Option<&WorkspaceId>,
        theme_id: &str,
        keep_count: Option<u32>,
        older_than_days: Option<u32>,
    ) -> anyhow::Result<BackupCleanupResult> {
        validate_theme_id(theme_id)?;
        let (source, _) = parse_theme_id(theme_id)?;
        if source.is_built_in() {
            return Err(
                CogxError::new(ErrorCode::NotSupported, "built-in theme has no backups").into(),
            );
        }
        let backup_root = match workspace_id {
            Some(id) => {
                if !source.is_local() {
                    return Err(CogxError::new(
                        ErrorCode::NotSupported,
                        "only workspace themes have workspace backups",
                    )
                    .into());
                }
                let record = self.registered_workspace_record(id)?;
                PathBuf::from(&record.path)
                    .join(COGX_DIR_NAME)
                    .join("backups")
                    .join("themes")
                    .join(theme_id)
            }
            None => self
                .global_root()
                .ok_or_else(|| CogxError::internal("global root is unavailable"))?
                .join("backups")
                .join("themes")
                .join(theme_id),
        };
        let result = cleanup_backups(&backup_root, keep_count, older_than_days, now_unix_ms())?;
        if result.deleted_backups > 0 {
            self.logger.log_system(
                "info",
                workspace_id,
                None,
                "theme.cleanup_backups",
                "CLEANED",
                Some(
                    format!(
                        "theme={theme_id} deleted={} freed_bytes={}",
                        result.deleted_backups, result.freed_bytes
                    )
                    .as_str(),
                ),
            );
        }
        Ok(result)
    }
}

// 读取现有主题目录的版本号；缺失或非法时回退 0.0.0。
fn theme_directory_version(directory: &Path, theme_name: &str) -> String {
    let raw = match fs::read(directory.join("meta.json")) {
        Ok(value) => value,
        Err(_) => return "0.0.0".to_string(),
    };
    match parse_theme_meta(theme_name, &raw) {
        Ok(meta) => meta.version,
        Err(_) => "0.0.0".to_string(),
    }
}
