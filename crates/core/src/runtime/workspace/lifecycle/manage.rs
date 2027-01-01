//! 工作区管理：偏好、重命名、注销、移动、重新定位、排序、站点数据清理与登记。

use std::path::PathBuf;
use std::sync::Arc;

use crate::CogxError;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::contract::WorkspaceUpdateParams;
use crate::contract::WorkspaceView;
use serde_json::json;

use crate::runtime::state::CoreRuntime;
use crate::runtime::workspace::WorkspaceRuntime;

// 规范化“打开工作区”的启动器标识列表：去空白、去重且至少保留一项。
fn normalize_open_with(values: &[String]) -> anyhow::Result<Vec<String>> {
    let mut result: Vec<String> = Vec::new();
    for raw in values {
        let value = raw.trim();
        if value.is_empty() {
            continue;
        }
        if !result.iter().any(|item| item == value) {
            result.push(value.to_string());
        }
    }
    if result.is_empty() {
        return Err(CogxError::invalid_argument("open_with requires at least one launcher").into());
    }
    Ok(result)
}

// 把运行时里扫描到的插件与添加到工作区条目收集进去重列表。
fn collect_runtime_plugin_ids(runtime: &WorkspaceRuntime, plugin_ids: &mut Vec<PluginId>) {
    for plugin_id in runtime.scanned_plugin_ids() {
        if !plugin_ids.contains(&plugin_id) {
            plugin_ids.push(plugin_id);
        }
    }
    for entry in runtime.entries_snapshot() {
        let plugin_id = entry.plugin_id();
        if !plugin_ids.contains(&plugin_id) {
            plugin_ids.push(plugin_id);
        }
    }
}

impl CoreRuntime {
    /// 合并应用工作区更新参数：至少传一个字段，返回最新工作区视图。
    ///
    /// 先完成全部可预判校验，再按「名称 → 偏好」顺序落盘；偏好写盘失败时回滚名称，
    /// 保证调用方收到错误时不会留下部分生效的状态。
    pub fn update_workspace(
        &self,
        params: &WorkspaceUpdateParams,
    ) -> anyhow::Result<WorkspaceView> {
        let has_prefs = params.clear_auth_on_update.is_some()
            || params.open_with.is_some()
            || params.keep_tabs_on_close.is_some()
            || params.auto_start.is_some()
            || params.file_open.is_some();
        if params.name.is_none() && !has_prefs {
            return Err(CogxError::invalid_argument(
                "workspace.update requires at least one field to update",
            )
            .into());
        }
        let record_before = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(&params.workspace_id)?
        };
        let root = PathBuf::from(&record_before.path);
        // 偏好先在内存中校验并合并：非法参数（例如 open_with 为空）在写任何文件前就返回。
        let mut meta = crate::read_workspace_meta(&root);
        let mut pref_details: Vec<String> = Vec::new();
        if has_prefs {
            if let Some(value) = params.clear_auth_on_update {
                meta.preferences.clear_auth_on_update = value;
                pref_details.push(format!("clear_auth_on_update={value}"));
            }
            if let Some(values) = params.open_with.as_deref() {
                meta.preferences.open_with = normalize_open_with(values)?;
                pref_details.push(format!(
                    "open_with={}",
                    meta.preferences.open_with.join(",")
                ));
            }
            if let Some(value) = params.keep_tabs_on_close {
                meta.preferences.keep_tabs_on_close = value;
                pref_details.push(format!("keep_tabs_on_close={value}"));
            }
            if let Some(values) = params.auto_start.as_deref() {
                meta.preferences.auto_start = values.to_vec();
                pref_details.push(format!("auto_start={}", meta.preferences.auto_start.len()));
            }
            if let Some(values) = params.file_open.as_ref() {
                meta.preferences.file_open =
                    crate::file_open::normalize_file_open_preferences(values);
                pref_details.push(format!(
                    "file_open={}",
                    meta.preferences.file_open.rules.len()
                ));
            }
        }
        // 1. 名称变更：唯一性与落盘由 registry 负责，失败直接返回，不改动其它文件。
        let mut record = record_before.clone();
        if let Some(name) = params.name.as_deref() {
            record = {
                let mut registry = self.workspace.registry();
                registry.rename(&params.workspace_id, name)?
            };
        }
        let renamed = record.name != record_before.name;
        // 2. 偏好写盘；失败时把名称改回旧值，避免“调用方看到失败但名称已变”。
        if has_prefs && let Err(error) = crate::write_workspace_meta(&root, &meta) {
            if renamed {
                let rollback = {
                    let mut registry = self.workspace.registry();
                    registry.rename(&params.workspace_id, &record_before.name)
                };
                if let Err(rollback_error) = rollback {
                    self.logger.log_system(
                        "error",
                        Some(&params.workspace_id),
                        None,
                        "workspace.manage",
                        "RENAME_ROLLBACK_FAILED",
                        Some(rollback_error.to_string().as_str()),
                    );
                }
            }
            return Err(error);
        }
        // 3. 全部写盘成功后统一记日志并广播一次变化。
        if params.name.is_some() {
            self.logger.log_system(
                "info",
                Some(&params.workspace_id),
                None,
                "workspace.manage",
                "RENAMED",
                Some(format!("name={}", record.name).as_str()),
            );
        }
        if has_prefs {
            let detail = pref_details.join(" ");
            let message = if detail.is_empty() {
                None
            } else {
                Some(detail.as_str())
            };
            self.logger.log_system(
                "info",
                Some(&params.workspace_id),
                None,
                "workspace.manage",
                "PREFERENCES_UPDATED",
                message,
            );
        }
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": params.workspace_id.as_str() }),
        );
        let is_open = self.is_workspace_open(&params.workspace_id);
        Ok(self.workspace_view(&record, is_open))
    }

    /// 更新工作区偏好并写回 `workspace.json`；等价于只传偏好字段的 `update_workspace`。
    pub fn update_workspace_preferences(
        &self,
        workspace_id: &WorkspaceId,
        clear_auth_on_update: Option<bool>,
        open_with: Option<&[String]>,
        keep_tabs_on_close: Option<bool>,
        auto_start: Option<&[crate::contract::StartupTarget]>,
        file_open: Option<&crate::contract::FileOpenPreferences>,
    ) -> anyhow::Result<WorkspaceView> {
        let params = WorkspaceUpdateParams {
            workspace_id: workspace_id.clone(),
            name: None,
            clear_auth_on_update,
            open_with: open_with.map(|values| values.to_vec()),
            keep_tabs_on_close,
            auto_start: auto_start.map(|values| values.to_vec()),
            file_open: file_open.cloned(),
        };
        self.update_workspace(&params)
    }

    /// 重命名工作区：写盘后广播，返回最新视图。
    pub fn rename_workspace(
        &self,
        workspace_id: &WorkspaceId,
        name: &str,
    ) -> anyhow::Result<WorkspaceView> {
        let record = {
            let mut registry = self.workspace.registry();
            registry.rename(workspace_id, name)?
        };
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.manage",
            "RENAMED",
            Some(format!("name={}", record.name).as_str()),
        );
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, self.is_workspace_open(workspace_id)))
    }

    /// 注销工作区：先关闭运行时并清理站点数据，再从索引移除；磁盘文件保留。
    ///
    /// 工作区未打开时临时加载运行时扫描一次，确保残留的 Weblet 站点数据也能清理。
    pub fn unregister_workspace(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<WorkspaceView> {
        let existing = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)?
        };
        let plugin_ids = self.collect_site_profile_plugin_ids(workspace_id, &existing);
        if self.has_workspace_runtime(workspace_id) {
            self.close_workspace(workspace_id)?;
        }
        let record = {
            let mut registry = self.workspace.registry();
            registry.unregister(workspace_id)?
        };
        self.remove_site_profiles(workspace_id, &plugin_ids);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.manage",
            "UNREGISTERED",
            Some(format!("name={} plugins={}", record.name, plugin_ids.len()).as_str()),
        );
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, false))
    }

    /// 移动工作区目录：先关闭运行时，再移动目录并更新索引路径；短 ID 与站点数据保留。
    pub fn move_workspace(
        &self,
        workspace_id: &WorkspaceId,
        target: &std::path::Path,
    ) -> anyhow::Result<WorkspaceView> {
        if self.has_workspace_runtime(workspace_id) {
            self.close_workspace(workspace_id)?;
        }
        let record = {
            let mut registry = self.workspace.registry();
            registry.move_to(workspace_id, target)?
        };
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.manage",
            "MOVED",
            Some(format!("name={}", record.name).as_str()),
        );
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, false))
    }

    /// 重新定位失效工作区：关闭运行时并更新登记路径，短 ID 不变。
    pub fn relocate_workspace(
        &self,
        workspace_id: &WorkspaceId,
        directory: &std::path::Path,
    ) -> anyhow::Result<WorkspaceView> {
        if self.has_workspace_runtime(workspace_id) {
            self.close_workspace(workspace_id)?;
        }
        let record = {
            let mut registry = self.workspace.registry();
            registry.relocate(workspace_id, directory)?
        };
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.manage",
            "RELOCATED",
            Some(format!("name={}", record.name).as_str()),
        );
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, false))
    }

    /// 调整工作区顺序：数组顺序即启动顺序，写盘后广播。
    pub fn reorder_workspaces(
        &self,
        ordered: &[WorkspaceId],
    ) -> anyhow::Result<Vec<WorkspaceView>> {
        let records = {
            let mut registry = self.workspace.registry();
            registry.reorder(ordered)?
        };
        self.logger.log_system(
            "info",
            None,
            None,
            "workspace.manage",
            "REORDERED",
            Some(format!("count={}", ordered.len()).as_str()),
        );
        self.broadcast_host_event(crate::contract::HOST_EVENT_WORKSPACES_CHANGED, json!({}));
        Ok(records
            .iter()
            .map(|record| self.workspace_view(record, self.is_workspace_open(&record.workspace_id)))
            .collect())
    }

    /// 收集工作区注销时需要清理站点数据的插件标识：已打开直接读运行时，未打开临时加载扫描一次。
    pub fn collect_site_profile_plugin_ids(
        &self,
        workspace_id: &WorkspaceId,
        record: &WorkspaceRecord,
    ) -> Vec<PluginId> {
        let existing = {
            let workspaces = self.workspace.runtimes();
            workspaces.get(workspace_id).cloned()
        };
        if let Some(runtime) = existing {
            let mut plugin_ids: Vec<PluginId> = Vec::new();
            collect_runtime_plugin_ids(&runtime, &mut plugin_ids);
            return plugin_ids;
        }
        match WorkspaceRuntime::load(
            record.clone(),
            Arc::clone(&self.mount_sources),
            self.built_in_root.clone(),
        ) {
            Ok(runtime) => {
                let mut plugin_ids: Vec<PluginId> = Vec::new();
                collect_runtime_plugin_ids(&runtime, &mut plugin_ids);
                plugin_ids
            }
            Err(error) => {
                self.logger.log_system(
                    "warn",
                    Some(workspace_id),
                    None,
                    "workspace.site_data",
                    "SCAN_FAILED",
                    Some(error.to_string().as_str()),
                );
                Vec::new()
            }
        }
    }

    /// 在后台清理指定工作区若干插件的 Weblet 站点数据 profile；失败记警告日志。
    pub fn remove_site_profiles(&self, workspace_id: &WorkspaceId, plugin_ids: &[PluginId]) {
        if !self.window_port.has_window_layer() {
            return;
        }
        for plugin_id in plugin_ids {
            let profile = crate::weblet::profile_identifier(workspace_id, plugin_id);
            let logger = Arc::clone(&self.logger);
            let workspace = workspace_id.clone();
            let plugin = plugin_id.clone();
            self.window_port.remove_webview_profile(
                profile,
                Box::new(move |result| match result {
                    Ok(()) => logger.log_system(
                        "info",
                        Some(&workspace),
                        Some(&plugin),
                        "plugin.site_data",
                        "CLEANED",
                        None,
                    ),
                    Err(error) => logger.log_system(
                        "warn",
                        Some(&workspace),
                        Some(&plugin),
                        "plugin.site_data",
                        "CLEAN_FAILED",
                        Some(error.to_string().as_str()),
                    ),
                }),
            );
        }
    }

    /// 登记工作区：初始化 `.cogx/` 并写入全局登记表，不自动打开；登记后校对一次插件目录。
    pub fn register_workspace(
        &self,
        directory: &str,
        name: Option<&str>,
    ) -> anyhow::Result<WorkspaceView> {
        let mut registry = self.workspace.registry();
        let record = registry.register(std::path::Path::new(directory), name)?;
        drop(registry);
        if let Err(error) = self.reconcile_workspace_plugins(&record.workspace_id) {
            self.logger.log_system(
                "warn",
                Some(&record.workspace_id),
                None,
                "workspace.plugins",
                "RECONCILE_FAILED",
                Some(error.to_string().as_str()),
            );
        }
        self.logger.log_system(
            "info",
            Some(&record.workspace_id),
            None,
            "workspace.manage",
            "REGISTERED",
            Some(format!("name={}", record.name).as_str()),
        );
        let view = self.workspace_view(&record, false);
        self.broadcast_host_event(crate::contract::HOST_EVENT_WORKSPACES_CHANGED, json!({}));
        Ok(view)
    }
}
