// 工作区插件安装与升级：把 GitHub 源打包的插件 zip 解压到全局源缓存并登记到工作区。

use std::cmp::Ordering;
use std::path::Path;

use cogx_fs as fs;

use crate::CogxError;
use crate::asset::AssetKind;
use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::PluginView;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::lock_recover;
use crate::plugin::ScannedPlugin;
use crate::plugin::backup::snapshot_source;
use crate::plugin::store::PluginPatch;
use crate::runtime::state::CoreRuntime;
use crate::source_manifest::compare_semver;
use crate::source_manifest::is_valid_semver;
use crate::time::now_unix_ms;

// 新目录就位后若重扫或写登记失败，把旧目录换回来并清理临时目录。
fn rollback_plugin_swap(target: &Path, old_stash: &Path, temp_root: &Path) {
    let _ = fs::remove_dir_all(target);
    if old_stash.exists() {
        let _ = fs::rename(old_stash, target);
    }
    let _ = fs::remove_dir_all(temp_root);
}

impl CoreRuntime {
    /// 安装或更新 GitHub 源插件包：校验来源、解压到缓存目录、保留旧记录或自动添加，返回最新视图。
    pub fn install_github_plugin(
        &self,
        workspace_id: &WorkspaceId,
        source_id: &SourceId,
        plugin_name: &PluginName,
        archive_bytes: &[u8],
    ) -> anyhow::Result<PluginView> {
        if !source_id.is_github() {
            return Err(CogxError::invalid_argument(
                "only github sources support plugin installation",
            )
            .into());
        }
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let plugin_id = PluginId::from_parts(source_id, plugin_name);
        let install_root = self.mount_sources().github_plugin_install_root(source_id)?;
        let target = install_root.join(plugin_name.as_str());
        let existing_scanned = runtime.scanned_plugin(&plugin_id);
        let existing_dir = if target.is_dir() {
            Some(target.clone())
        } else {
            existing_scanned
                .as_ref()
                .map(|item| item.directory.clone())
                .filter(|directory| directory.is_dir())
        };
        let had_existing = existing_dir.is_some();

        let temp_root = self
            .global_root()
            .ok_or_else(|| CogxError::internal("global root is unavailable"))?
            .join("cache")
            .join("tmp")
            .join(format!(
                "install-{}-{}",
                source_id.as_str(),
                plugin_name.as_str()
            ));
        if temp_root.exists() {
            fs::remove_dir_all(&temp_root)?;
        }
        fs::create_dir_all(&temp_root)?;
        let archive_path = temp_root.join("package.zip");
        fs::write(&archive_path, archive_bytes)?;
        let extract_dir = temp_root.join("extract");
        let mut ignore_progress = |_current: u64, _total: u64| {};
        let extract_result =
            crate::import::extract_zip_safely(&archive_path, &extract_dir, &mut ignore_progress);
        if let Err(error) = extract_result {
            let _ = fs::remove_dir_all(&temp_root);
            return Err(error);
        }
        let mut matched: Option<ScannedPlugin> = None;
        for plugin in crate::plugin::scan_plugins(&extract_dir)? {
            if plugin.plugin_name == *plugin_name {
                matched = Some(plugin);
                break;
            }
        }
        let Some(scanned) = matched else {
            let _ = fs::remove_dir_all(&temp_root);
            return Err(CogxError::invalid_argument("插件包内没有匹配的插件目录").into());
        };
        let new_version = scanned.meta.version.clone();

        // 已安装时不允许降级覆盖；较低版本只能通过备份回退。
        if let Some(existing) = &existing_scanned
            && let Some(Ordering::Less) = compare_semver(&new_version, &existing.meta.version)
        {
            let _ = fs::remove_dir_all(&temp_root);
            return Err(CogxError::invalid_argument(
                "插件包版本低于当前已安装版本，不允许降级覆盖",
            )
            .into());
        }

        // 更新前把旧代码快照到工作区备份目录，便于在代码备份页回退。
        let mut backup_name: Option<String> = None;
        if let Some(old_dir) = &existing_dir {
            let backup_root =
                AssetKind::Plugin.workspace_target_backup_root(&runtime.root, plugin_id.as_str());
            let backup_version = existing_scanned
                .as_ref()
                .map(|item| item.meta.version.as_str())
                .filter(|version| is_valid_semver(version))
                .unwrap_or("unknown");
            let snapshot = snapshot_source(&backup_root, old_dir, now_unix_ms(), backup_version)?;
            backup_name = Some(snapshot.name);
        }

        if had_existing {
            self.terminate_plugin_instance(workspace_id, &plugin_id);
        }
        fs::create_dir_all(&install_root)?;
        let old_stash = temp_root.join("previous-plugin");
        if target.exists() {
            fs::rename(&target, &old_stash).map_err(|error| {
                let _ = fs::remove_dir_all(&temp_root);
                CogxError::internal(format!("备份旧插件目录失败：{error}"))
            })?;
        }
        if let Err(error) = fs::rename(&scanned.directory, &target) {
            rollback_plugin_swap(&target, &old_stash, &temp_root);
            return Err(CogxError::internal(format!("安装插件目录失败：{error}")).into());
        }

        if let Err(error) = runtime.rescan() {
            rollback_plugin_swap(&target, &old_stash, &temp_root);
            let _ = runtime.rescan();
            return Err(error);
        }
        let record_exists = {
            let store = lock_recover(&runtime.store);
            store.entry(&plugin_id).is_some()
        };
        if !record_exists {
            let mut store = lock_recover(&runtime.store);
            let patch = PluginPatch {
                added: Some(true),
                enabled: Some(true),
                ..PluginPatch::default()
            };
            if let Err(error) = store.apply_patch(&plugin_id, &patch) {
                drop(store);
                rollback_plugin_swap(&target, &old_stash, &temp_root);
                let _ = runtime.rescan();
                return Err(error);
            }
        }
        if let Err(error) = runtime.storage.initialize_usage(&plugin_id) {
            rollback_plugin_swap(&target, &old_stash, &temp_root);
            let _ = runtime.rescan();
            return Err(error);
        }
        let _ = fs::remove_dir_all(&temp_root);
        let view = self.build_plugin_view_for(&runtime, workspace_id, &plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        let action = if had_existing { "UPDATED" } else { "INSTALLED" };
        let detail = match &backup_name {
            Some(name) => format!(
                "source={} version={} backup={}",
                source_id.as_str(),
                new_version,
                name
            ),
            None => format!("source={} version={}", source_id.as_str(), new_version),
        };
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(&plugin_id),
            "plugin.manage",
            action,
            Some(detail.as_str()),
        );
        Ok(view)
    }

    /// 卸载 GitHub 源插件：停止实例、删除全局源缓存代码与工作区登记记录，保留数据、配置与授权。
    pub fn uninstall_github_plugin(
        &self,
        workspace_id: &WorkspaceId,
        source_id: &SourceId,
        plugin_name: &PluginName,
    ) -> anyhow::Result<bool> {
        if !source_id.is_github() {
            return Err(CogxError::invalid_argument(
                "only github sources support plugin uninstallation",
            )
            .into());
        }
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let plugin_id = PluginId::from_parts(source_id, plugin_name);
        let install_root = self.mount_sources().github_plugin_install_root(source_id)?;
        let target = install_root.join(plugin_name.as_str());
        self.terminate_plugin_instance(workspace_id, &plugin_id);
        self.clear_wallpaper_slots_for_plugin(workspace_id, &plugin_id);
        let had_code = target.is_dir();
        if had_code {
            fs::remove_dir_all(&target)
                .map_err(|error| CogxError::internal(format!("删除插件目录失败：{error}")))?;
        }
        let had_record = {
            let mut store = lock_recover(&runtime.store);
            let existed = store.entry(&plugin_id).is_some();
            if existed {
                store.remove_entry(&plugin_id)?;
            }
            existed
        };
        runtime.rescan()?;
        self.remove_site_profiles(workspace_id, std::slice::from_ref(&plugin_id));
        self.notify_plugins_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(&plugin_id),
            "plugin.manage",
            "UNINSTALLED",
            Some(format!("source={}", source_id.as_str()).as_str()),
        );
        Ok(had_code || had_record)
    }
}
