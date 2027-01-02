// 工作区插件安装：把 GitHub 源打包的插件 zip 解压到全局源缓存并登记添加到工作区。

use cogx_fs as fs;

use crate::CogxError;
use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::PluginView;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::lock_recover;
use crate::plugin::ScannedPlugin;
use crate::plugin::store::PluginPatch;
use crate::runtime::state::CoreRuntime;

impl CoreRuntime {
    /// 安装 GitHub 源插件包并自动添加到工作区：校验来源、解压到缓存目录、重扫并写入登记记录。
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
        let install_root = self.mount_sources().github_plugin_install_root(source_id)?;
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
        fs::create_dir_all(&install_root)?;
        let target = install_root.join(plugin_name.as_str());
        if target.exists() {
            fs::remove_dir_all(&target)?;
        }
        fs::rename(&scanned.directory, &target)
            .map_err(|error| CogxError::internal(format!("安装插件目录失败：{error}")))?;
        let _ = fs::remove_dir_all(&temp_root);

        runtime.rescan()?;
        let plugin_id = PluginId::from_parts(source_id, plugin_name);
        {
            let mut store = lock_recover(&runtime.store);
            let patch = PluginPatch {
                added: Some(true),
                enabled: Some(true),
                ..PluginPatch::default()
            };
            store.apply_patch(&plugin_id, &patch)?;
        }
        runtime.storage.initialize_usage(&plugin_id)?;
        let view = self.build_plugin_view_for(&runtime, workspace_id, &plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(&plugin_id),
            "plugin.manage",
            "INSTALLED",
            Some(format!("source={}", source_id.as_str()).as_str()),
        );
        Ok(view)
    }
}
