//! 插件管理操作：克隆、默认形态、配置读写与私有插件删除。

use cogx_fs as fs;
use std::collections::BTreeSet;
use std::sync::Arc;

use crate::CogxError;
use crate::contract::ErrorCode;
use crate::contract::PluginConfig;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginUpdateParams;
use crate::contract::PluginView;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::plugin::store::PluginPatch;
use crate::time::now_unix_ms;
use serde_json::Value;
use serde_json::json;

use crate::runtime::state::CoreRuntime;

impl CoreRuntime {
    /// 合并应用插件更新补丁：只处理传入字段，返回最新插件资源。
    ///
    /// 多字段补丁一次写入 `plugins.json`，只构建一次视图并通知一次；日志仍按字段分别记录。
    pub fn update_plugin(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        patch: &PluginUpdateParams,
    ) -> anyhow::Result<PluginView> {
        let default_mode_update = if patch.clear_default_mode == Some(true) {
            Some(None)
        } else {
            patch.default_mode.map(Some)
        };
        let has_patch = patch.favorited.is_some()
            || patch.enabled.is_some()
            || patch.auto_reload.is_some()
            || patch.navbar.is_some()
            || patch.open_with_workspace.is_some()
            || default_mode_update.is_some();
        if !has_patch {
            return self.plugin_view(workspace_id, plugin_id);
        }
        let runtime = self.workspace_runtime(workspace_id)?;
        if default_mode_update.is_some() {
            runtime.rescan()?;
            let scanned = match runtime.scanned_plugin(plugin_id) {
                Some(value) => value,
                None => return Err(CogxError::not_found("plugin is not installed").into()),
            };
            if scanned.meta.weblet.is_some() && default_mode_update == Some(Some(PluginMode::Dock))
            {
                return Err(
                    CogxError::invalid_argument("weblet plugin can only run as solo").into(),
                );
            }
        }
        if patch.enabled.is_some() {
            let source = plugin_id.source()?;
            if source.is_built_in() {
                if runtime.scanned_plugin(plugin_id).is_none() {
                    return Err(CogxError::not_found("plugin is not installed").into());
                }
            } else {
                let current_favorited = {
                    let store = runtime
                        .store
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    store
                        .entry(plugin_id)
                        .map(|item| item.favorited)
                        .unwrap_or(false)
                };
                let favorited_after_patch = match patch.favorited {
                    Some(value) => value,
                    None => current_favorited,
                };
                if !favorited_after_patch {
                    return Err(
                        CogxError::new(ErrorCode::NotSupported, "plugin is not favorited").into(),
                    );
                }
            }
        }
        let store_patch = PluginPatch {
            favorited: patch.favorited,
            enabled: patch.enabled,
            auto_reload: patch.auto_reload,
            navbar: patch.navbar,
            open_with_workspace: patch.open_with_workspace,
            default_mode: default_mode_update,
        };
        let outcome = {
            let mut store = runtime
                .store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.apply_patch(plugin_id, &store_patch)?
        };
        if outcome.favorited_cleared || outcome.disabled {
            self.terminate_plugin_instance(workspace_id, plugin_id);
        }
        if let Some(navbar) = patch.navbar {
            self.event_sink
                .push_injection_change(self, workspace_id, plugin_id, navbar);
        }
        let view = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        if let Some(favorited) = patch.favorited {
            self.logger.log_system(
                "info",
                Some(workspace_id),
                Some(plugin_id),
                "plugin.manage",
                "FAVORITE_UPDATED",
                Some(format!("favorited={favorited}").as_str()),
            );
        }
        if let Some(enabled) = patch.enabled {
            self.logger.log_system(
                "info",
                Some(workspace_id),
                Some(plugin_id),
                "plugin.manage",
                "ENABLED_UPDATED",
                Some(format!("enabled={enabled}").as_str()),
            );
        }
        if let Some(auto_reload) = patch.auto_reload {
            self.logger.log_system(
                "info",
                Some(workspace_id),
                Some(plugin_id),
                "plugin.manage",
                "AUTO_RELOAD_UPDATED",
                Some(format!("auto_reload={auto_reload}").as_str()),
            );
        }
        if let Some(navbar) = patch.navbar {
            self.logger.log_system(
                "info",
                Some(workspace_id),
                Some(plugin_id),
                "plugin.manage",
                "NAVBAR_UPDATED",
                Some(format!("navbar={navbar}").as_str()),
            );
        }
        if let Some(open_with_workspace) = patch.open_with_workspace {
            self.logger.log_system(
                "info",
                Some(workspace_id),
                Some(plugin_id),
                "plugin.manage",
                "OPEN_WITH_WORKSPACE_UPDATED",
                Some(format!("open_with_workspace={open_with_workspace}").as_str()),
            );
        }
        if let Some(mode) = default_mode_update {
            let mode_text = match mode {
                Some(PluginMode::Dock) => "dock",
                Some(PluginMode::Solo) => "solo",
                None => "auto",
            };
            self.logger.log_system(
                "info",
                Some(workspace_id),
                Some(plugin_id),
                "plugin.manage",
                "DEFAULT_MODE_UPDATED",
                Some(format!("mode={mode_text}").as_str()),
            );
        }
        Ok(view)
    }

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
            .join(crate::workspace::COGX_DIR_NAME)
            .join("storage");
        let cloned = crate::clone_plugin(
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
            let _ = cogx_fs::remove_dir_all(&cloned.directory);
            if let Some(directory) = &cloned.storage_directory {
                let _ = cogx_fs::remove_dir_all(directory);
            }
            return Err(error);
        }
        runtime.rescan()?;
        runtime.storage.initialize_usage(&new_plugin_id)?;
        let view = self.build_plugin_view_for(&runtime, workspace_id, &new_plugin_id)?;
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
        let view = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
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
        let view = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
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
        let previous = crate::effective_config(&runtime.root, plugin_id, &scanned.meta.config);
        let saved = crate::save_config(&runtime.root, plugin_id, &scanned.meta.config, values)?;
        self.update_plugin_config(workspace_id, plugin_id, saved.clone());
        let changes = crate::runtime::state::plugin_config::changed_config_keys(&previous, &saved);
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
            .join(crate::workspace::COGX_DIR_NAME)
            .join("backups")
            .join("plugins")
            .join(plugin_id.as_str());
        let snapshot = crate::plugin::backup::snapshot_source(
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
}
