//! 工作区生命周期：登记、打开、关闭、重命名、注销、移动、排序、启动计划、空闲自动卸载与窗口实例终止。

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::Token;
use cogx_core::contract::ExternalEditor;
use cogx_core::contract::InstanceState;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::StartupMode;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::WorkspaceRecord;
use cogx_core::contract::WorkspaceView;
use cogx_core::identity::HostCapability;
use cogx_core::time::elapsed_ms_since;
use serde_json::json;

use crate::state::BatchItem;
use crate::state::ServerState;
use crate::state::WakePlacement;
use crate::window::WindowRequest;
use crate::workspace::WorkspaceRuntime;

/// 启动流程的打开计划：要打开的工作区顺序与是否显示控制中心。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StartupPlan {
    /// 按启动偏好计算出的工作区打开顺序。
    pub workspace_ids: Vec<WorkspaceId>,
    /// 本次启动是否需要展示控制中心窗口。
    pub show_control_window: bool,
}

impl ServerState {
    /// 取已打开工作区的运行时；未打开返回 NOT_FOUND。
    pub fn workspace_runtime(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<Arc<WorkspaceRuntime>> {
        let workspaces = match self.workspaces.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match workspaces.get(workspace_id) {
            Some(runtime) => Ok(Arc::clone(runtime)),
            None => Err(CogxError::not_found("workspace is not open").into()),
        }
    }

    /// 列出全局工作区，并标记每个工作区当前是否已打开。
    pub fn list_workspaces(&self) -> anyhow::Result<Vec<WorkspaceView>> {
        let registry = match self.workspace_registry.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let workspaces = match self.workspaces.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut views = Vec::new();
        for record in registry.records() {
            let open = workspaces.contains_key(&record.workspace_id);
            views.push(self.workspace_view(record, open));
        }
        Ok(views)
    }

    /// 判断工作区是否已打开。
    pub(crate) fn is_workspace_open(&self, workspace_id: &WorkspaceId) -> bool {
        let workspaces = match self.workspaces.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        workspaces.contains_key(workspace_id)
    }

    /// 组装工作区视图：补齐主题色、失效状态、插件名称列表与偏好。
    pub(crate) fn workspace_view(&self, record: &WorkspaceRecord, open: bool) -> WorkspaceView {
        let missing = match fs::metadata(&record.path) {
            Ok(metadata) => !metadata.is_dir(),
            Err(_) => true,
        };
        let meta = cogx_core::read_workspace_meta(PathBuf::from(&record.path).as_path());
        let plugin_titles = self.workspace_plugin_titles(record);
        WorkspaceView::from_record_details(record, open, missing, plugin_titles, &meta.preferences)
    }

    // 收集工作区可识别的插件展示名称：已打开用运行时快照，未打开扫描本地私有目录与内置目录。
    fn workspace_plugin_titles(&self, record: &WorkspaceRecord) -> Vec<String> {
        let mut items: Vec<(String, String)> = Vec::new();
        {
            let workspaces = match self.workspaces.read() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if let Some(runtime) = workspaces.get(&record.workspace_id) {
                let scanned = runtime.scanned_snapshot();
                let mut names: Vec<(String, String)> = Vec::new();
                for plugin in scanned.values() {
                    names.push((
                        plugin.plugin_name.as_str().to_string(),
                        plugin_title(&plugin.meta.title, plugin.plugin_name.as_str()),
                    ));
                }
                names.sort_by(|left, right| left.0.cmp(&right.0));
                return names.into_iter().map(|(_, title)| title).collect();
            }
        }
        let root = PathBuf::from(&record.path);
        if let Ok(plugins) = cogx_core::scan_plugins(&root.join(".cogx").join("plugins")) {
            for plugin in plugins {
                items.push((
                    plugin.plugin_name.as_str().to_string(),
                    plugin_title(&plugin.meta.title, plugin.plugin_name.as_str()),
                ));
            }
        }
        if !self.built_in_root.as_os_str().is_empty()
            && let Ok(plugins) = cogx_core::scan_plugins(&self.built_in_root)
        {
            for plugin in plugins {
                items.push((
                    plugin.plugin_name.as_str().to_string(),
                    plugin_title(&plugin.meta.title, plugin.plugin_name.as_str()),
                ));
            }
        }
        items.sort_by(|left, right| left.0.cmp(&right.0));
        items.into_iter().map(|(_, title)| title).collect()
    }

    /// 更新工作区偏好（清空授权开关、外部编辑器）并写回 `workspace.json`。
    pub fn update_workspace_preferences(
        &self,
        workspace_id: &WorkspaceId,
        clear_auth_on_update: Option<bool>,
        external_editor: Option<ExternalEditor>,
    ) -> anyhow::Result<WorkspaceView> {
        let record = {
            let registry = match self.workspace_registry.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            match registry.record(workspace_id) {
                Some(value) => value,
                None => {
                    return Err(CogxError::not_found(format!(
                        "workspace not found: {}",
                        workspace_id.as_str()
                    ))
                    .into());
                }
            }
        };
        let root = PathBuf::from(&record.path);
        let mut meta = cogx_core::read_workspace_meta(&root);
        if let Some(value) = clear_auth_on_update {
            meta.preferences.clear_auth_on_update = value;
        }
        if let Some(value) = external_editor {
            meta.preferences.external_editor = value;
        }
        cogx_core::write_workspace_meta(&root, &meta)?;
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, self.is_workspace_open(workspace_id)))
    }

    /// 重命名工作区：写盘后广播，返回最新视图。
    pub fn rename_workspace(
        &self,
        workspace_id: &WorkspaceId,
        name: &str,
    ) -> anyhow::Result<WorkspaceView> {
        let record = {
            let mut registry = match self.workspace_registry.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            registry.rename(workspace_id, name)?
        };
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, self.is_workspace_open(workspace_id)))
    }

    /// 注销工作区：先关闭运行时并清理站点数据，再从索引移除；磁盘文件保留。
    pub fn unregister_workspace(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<WorkspaceView> {
        let mut plugin_ids: Vec<PluginId> = Vec::new();
        {
            let workspaces = match self.workspaces.read() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if let Some(runtime) = workspaces.get(workspace_id) {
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
        }
        if self.is_workspace_open(workspace_id) {
            let _ = self.close_workspace(workspace_id);
        }
        let record = {
            let mut registry = match self.workspace_registry.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            registry.unregister(workspace_id)?
        };
        self.remove_site_profiles(workspace_id, &plugin_ids);
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, false))
    }

    /// 移动工作区目录：先关闭运行时，再移动目录并更新索引路径；短 ID 与站点数据保留。
    pub fn move_workspace(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        target: &std::path::Path,
    ) -> anyhow::Result<WorkspaceView> {
        if self.is_workspace_open(workspace_id) {
            let _ = self.close_workspace(workspace_id);
        }
        let record = {
            let mut registry = match self.workspace_registry.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            registry.move_to(workspace_id, target)?
        };
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, false))
    }

    /// 重新定位失效工作区：关闭运行时并更新登记路径，短 ID 不变。
    pub fn relocate_workspace(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        directory: &std::path::Path,
    ) -> anyhow::Result<WorkspaceView> {
        if self.is_workspace_open(workspace_id) {
            let _ = self.close_workspace(workspace_id);
        }
        let record = {
            let mut registry = match self.workspace_registry.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            registry.relocate(workspace_id, directory)?
        };
        self.broadcast_host_event(
            "workspaces-changed",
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
            let mut registry = match self.workspace_registry.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            registry.reorder(ordered)?
        };
        self.broadcast_host_event("workspaces-changed", json!({}));
        Ok(records
            .iter()
            .map(|record| self.workspace_view(record, self.is_workspace_open(&record.workspace_id)))
            .collect())
    }

    /// 在后台清理指定工作区若干插件的 Weblet 站点数据 profile。
    pub(crate) fn remove_site_profiles(&self, workspace_id: &WorkspaceId, plugin_ids: &[PluginId]) {
        let Some(app) = self.app_handle.clone() else {
            return;
        };
        for plugin_id in plugin_ids {
            let profile = cogx_core::weblet::profile_identifier(workspace_id, plugin_id);
            let app_handle = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = app_handle.remove_profile(profile).await;
            });
        }
    }

    /// 登记工作区：初始化 `.cogx/` 并写入全局登记表，不自动打开。
    pub fn register_workspace(
        &self,
        directory: &str,
        name: Option<&str>,
        open_on_startup: bool,
    ) -> anyhow::Result<WorkspaceView> {
        let mut registry = match self.workspace_registry.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let record = registry.register(std::path::Path::new(directory), name, open_on_startup)?;
        drop(registry);
        let view = self.workspace_view(&record, false);
        self.broadcast_host_event("workspaces-changed", json!({}));
        Ok(view)
    }

    /// 打开工作区：校验并刷新登记信息、加载运行时、自动打开随工作区启用的插件。
    ///
    /// 已打开时只重新请求窗口层聚焦，不重复加载。
    pub fn open_workspace(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<WorkspaceView> {
        let existing = {
            let workspaces = match self.workspaces.read() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            workspaces.get(workspace_id).cloned()
        };
        if let Some(runtime) = existing {
            // 已打开的工作区再次请求打开时刷新最后使用时间，供“恢复上次工作区”使用。
            let touch_result = {
                let mut registry = match self.workspace_registry.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                registry.touch_opened(workspace_id)
            };
            if let Err(error) = touch_result {
                self.logger.log_system(
                    "warn",
                    Some(workspace_id),
                    None,
                    "workspace.registry",
                    "TOUCH_FAILED",
                    Some(error.to_string().as_str()),
                );
            }
            self.request_window(WindowRequest::OpenWorkspace {
                workspace_id: workspace_id.clone(),
                name: self.workspace_display_name(workspace_id),
            });
            self.broadcast_host_event(
                "workspaces-changed",
                json!({ "workspace_id": workspace_id.as_str() }),
            );
            return Ok(self.workspace_view(&runtime.record, true));
        }

        let (record, layout_rebuilt) = {
            let mut registry = match self.workspace_registry.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let outcome = registry.open(workspace_id.as_str())?;
            (outcome.record, outcome.layout_rebuilt)
        };
        if layout_rebuilt {
            self.logger.log_system(
                "warn",
                Some(&record.workspace_id),
                None,
                "workspace.layout",
                "REBUILT",
                Some("workspace .cogx layout was missing and has been rebuilt"),
            );
        }
        let runtime = WorkspaceRuntime::load(
            record.clone(),
            Arc::clone(&self.mount_sources),
            self.built_in_root.clone(),
        )?;
        let store_warning = {
            let store = match runtime.store.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.load_warning().map(|value| value.to_string())
        };
        if let Some(warning) = store_warning {
            self.logger.log_system(
                "warn",
                Some(&record.workspace_id),
                None,
                "workspace.plugins",
                "LOAD_WARNING",
                Some(warning.as_str()),
            );
        }
        if let Some(warning) = runtime.trash.load_warning() {
            self.logger.log_system(
                "warn",
                Some(&record.workspace_id),
                None,
                "workspace.trash",
                "LOAD_WARNING",
                Some(warning.as_str()),
            );
        }
        if let Some(warning) = runtime.preset_load_warning() {
            self.logger.log_system(
                "warn",
                Some(&record.workspace_id),
                None,
                "workspace.presets",
                "LOAD_WARNING",
                Some(warning.as_str()),
            );
        }
        if let Some(warning) = runtime.dock_load_warning() {
            self.logger.log_system(
                "warn",
                Some(&record.workspace_id),
                None,
                "workspace.dock",
                "LOAD_WARNING",
                Some(warning.as_str()),
            );
        }
        {
            let mut workspaces = match self.workspaces.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            workspaces.insert(workspace_id.clone(), Arc::clone(&runtime));
        }
        self.request_window(WindowRequest::OpenWorkspace {
            workspace_id: workspace_id.clone(),
            name: record.name.clone(),
        });
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.broadcast_host_event(
            "plugins-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );

        // 程序坞能力令牌：默认寄生于主窗；配置为 detached 时改为独立 dock.html 窗口形态。
        let dock_config = {
            let store = match runtime.dock_store.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.config().clone()
        };
        if dock_config.detached {
            if let Err(error) = self.ensure_dock_window_token(workspace_id) {
                self.logger.log_system(
                    "warn",
                    Some(workspace_id),
                    None,
                    "workspace.dock",
                    "TOKEN_FAILED",
                    Some(error.to_string().as_str()),
                );
            }
            self.request_window(WindowRequest::OpenDock {
                workspace_id: workspace_id.clone(),
            });
        } else if let Err(error) = self.ensure_dock_embedded_capability(workspace_id) {
            self.logger.log_system(
                "warn",
                Some(workspace_id),
                None,
                "workspace.dock",
                "TOKEN_FAILED",
                Some(error.to_string().as_str()),
            );
        }

        // 随工作区启用的插件进入批量启动队列：等上一个 window.cogx ready 后再启动下一个。
        let entries = runtime.entries_snapshot();
        let mut items: Vec<BatchItem> = Vec::new();
        for entry in entries {
            if !entry.enabled || !entry.open_with_workspace {
                continue;
            }
            items.push(BatchItem {
                plugin_id: entry.plugin_id(),
                placement: WakePlacement::Default,
            });
        }
        self.enqueue_batch(workspace_id, items);
        Ok(self.workspace_view(&record, true))
    }

    /// 关闭工作区：结束该工作区全部运行实例并卸载运行时，磁盘文件保持不动。
    pub fn close_workspace(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<WorkspaceView> {
        let record = {
            let registry = match self.workspace_registry.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            match registry
                .records()
                .iter()
                .find(|item| &item.workspace_id == workspace_id)
            {
                Some(value) => value.clone(),
                None => {
                    return Err(CogxError::not_found(format!(
                        "workspace not found: {}",
                        workspace_id.as_str()
                    ))
                    .into());
                }
            }
        };
        {
            let mut workspaces = match self.workspaces.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            workspaces.remove(workspace_id);
        }
        let targets = {
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let mut targets: Vec<(String, PluginMode)> = Vec::new();
            for entry in tokens.plugin_instances() {
                if entry.workspace_id.as_ref() != Some(workspace_id) {
                    continue;
                }
                let Some(domain) = entry.domain() else {
                    continue;
                };
                let Some(mode) = entry.plugin_mode else {
                    continue;
                };
                targets.push((domain, mode));
            }
            targets
        };
        for (domain, mode) in targets {
            self.terminate_instance(&domain, None, false, |_| {});
            if mode == PluginMode::Solo {
                self.request_window(WindowRequest::CloseSolo { domain });
            }
        }
        // 关闭该工作区的独立分屏预设窗与独立 Dock 窗，清理宿主能力令牌与批量队列。
        let (open_presets, dock_window_open) = {
            let mut open_presets = Vec::new();
            let mut dock_window_open = false;
            {
                let tokens = match self.tokens.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                for (_, entry) in tokens.capability_entries(workspace_id) {
                    if entry.embedded {
                        continue;
                    }
                    match entry.capability {
                        Some(HostCapability::Preset(preset_id)) => open_presets.push(preset_id),
                        Some(HostCapability::Dock) => dock_window_open = true,
                        None => {}
                    }
                }
            }
            (open_presets, dock_window_open)
        };
        for preset_id in open_presets {
            self.request_window(WindowRequest::ClosePresets {
                workspace_id: workspace_id.clone(),
                preset_id,
            });
        }
        if dock_window_open {
            self.request_window(WindowRequest::CloseDock {
                workspace_id: workspace_id.clone(),
            });
        }
        self.revoke_workspace_capabilities(workspace_id);
        {
            let mut queues = match self.batch_queues.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            queues.remove(workspace_id);
        }
        self.request_window(WindowRequest::CloseWorkspace {
            workspace_id: workspace_id.clone(),
        });
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.broadcast_host_event(
            "plugins-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, false))
    }

    /// 设置工作区是否随 CogX 启动自动打开，并广播工作区列表变化。
    pub fn set_workspace_open_on_startup(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        open_on_startup: bool,
    ) -> anyhow::Result<WorkspaceView> {
        let record = {
            let mut registry = match self.workspace_registry.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            registry.set_open_on_startup(workspace_id, open_on_startup)?
        };
        let open = self.is_workspace_open(workspace_id);
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, open))
    }

    /// 按启动偏好计算本次启动要打开的工作区与是否显示控制中心。
    ///
    /// 思路：恢复模式先放最后打开的工作区；开启批量拉起时再按登记顺序追加勾选项。
    pub(crate) fn startup_plan(&self) -> StartupPlan {
        let settings = self.settings.get();
        let (last_id, batch_ids) = {
            let registry = match self.workspace_registry.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let last_id = registry
                .last_opened_record()
                .map(|record| record.workspace_id);
            let mut batch_ids: Vec<WorkspaceId> = Vec::new();
            for record in registry.records() {
                if record.open_on_startup {
                    batch_ids.push(record.workspace_id.clone());
                }
            }
            (last_id, batch_ids)
        };
        let mut workspace_ids: Vec<WorkspaceId> = Vec::new();
        if settings.startup_mode == StartupMode::RestoreLastWorkspace
            && let Some(last) = &last_id
        {
            workspace_ids.push(last.clone());
        }
        if settings.batch_startup_enabled {
            for id in batch_ids {
                if !workspace_ids.contains(&id) {
                    workspace_ids.push(id);
                }
            }
        }
        let show_control_window = match settings.startup_mode {
            StartupMode::OpenControlCenter => true,
            StartupMode::RestoreLastWorkspace => last_id.is_none(),
        };
        StartupPlan {
            workspace_ids,
            show_control_window,
        }
    }

    /// 读取工作区显示名；未登记时退回短 ID，用于通知与确认窗口的来源标注。
    pub(crate) fn workspace_display_name(&self, workspace_id: &WorkspaceId) -> String {
        let registry = match self.workspace_registry.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for record in registry.records() {
            if &record.workspace_id == workspace_id {
                return record.name.clone();
            }
        }
        workspace_id.as_str().to_string()
    }

    /// 判断工作区是否已空闲：运行时存在，且没有运行中的插件实例与存活的归属窗口。
    pub(crate) fn workspace_is_idle(&self, workspace_id: &WorkspaceId) -> bool {
        let has_runtime = {
            let workspaces = match self.workspaces.read() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            workspaces.contains_key(workspace_id)
        };
        if !has_runtime {
            return false;
        }
        !self.has_running_instances(workspace_id) && !self.has_live_workspace_windows(workspace_id)
    }

    /// 工作区已无任何存活归属窗口与运行实例时，自动卸载运行时并广播关闭状态。
    ///
    /// 仅在接入真实 Tauri 窗口层时启用；通知/确认浮窗归属控制中心，不计入工作区存活。
    pub(crate) fn unload_workspace_if_idle(&self, workspace_id: &WorkspaceId) {
        if !self.has_tauri_window_layer() {
            return;
        }
        if !self.workspace_is_idle(workspace_id) {
            return;
        }
        let removed = {
            let mut workspaces = match self.workspaces.write() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            workspaces.remove(workspace_id)
        };
        if removed.is_none() {
            return;
        }
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.lifecycle",
            "AUTO_CLOSED",
            Some("all workspace windows and plugin instances are closed"),
        );
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.broadcast_host_event(
            "plugins-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
    }

    /// 结束承载在指定窗口里的插件实例（例如工作区主窗关闭时其 Dock iframe 全部终止）；返回结束数量。
    pub(crate) fn terminate_instances_in_window(
        &self,
        workspace_id: &WorkspaceId,
        window_label: &str,
    ) -> usize {
        let mut domains: Vec<String> = Vec::new();
        {
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            for entry in tokens.plugin_instances() {
                if entry.workspace_id.as_ref() == Some(workspace_id)
                    && entry.window_label.as_deref() == Some(window_label)
                    && let Some(domain) = entry.domain()
                {
                    domains.push(domain);
                }
            }
        }
        let mut terminated = 0usize;
        for domain in domains {
            if self
                .terminate_instance(&domain, None, false, |_| {})
                .is_some()
            {
                terminated += 1;
            }
        }
        terminated
    }
}

// 插件展示名称：标题为空时回退插件名。
fn plugin_title(title: &str, plugin_name: &str) -> String {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        plugin_name.to_string()
    } else {
        trimmed.to_string()
    }
}

// 启动阶段看护：超时未完成内部 ready 握手只记录故障并通知窗口层，不自动关闭插件。
pub(super) fn spawn_ready_timeout(
    state: Arc<ServerState>,
    domain: String,
    expected_token: Token,
    timeout_secs: u64,
) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(timeout_secs)).await;
        let target = {
            let tokens = match state.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            match tokens.find_by_domain(&domain) {
                Some((token, entry))
                    if token == expected_token && entry.state == Some(InstanceState::Loading) =>
                {
                    match (
                        entry.workspace_id.clone(),
                        entry.plugin_id(),
                        entry.started_at,
                    ) {
                        (Some(workspace_id), Some(plugin_id), Some(started_at)) => {
                            Some((workspace_id, plugin_id, started_at))
                        }
                        _ => None,
                    }
                }
                _ => None,
            }
        };
        let Some((workspace_id, plugin_id, started_at)) = target else {
            return;
        };
        let elapsed = elapsed_ms_since(started_at);
        state.logger.log_startup(
            "error",
            &workspace_id,
            &plugin_id,
            "cogx_api_ready",
            elapsed,
            Some("ready handshake timed out"),
        );
        state.report_fault(
            cogx_core::contract::PluginFaultKind::ReadyTimeout,
            workspace_id,
            plugin_id,
            domain,
            "ready handshake timed out",
        );
    });
}
