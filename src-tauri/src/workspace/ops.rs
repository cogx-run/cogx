//! 宿主工作区与插件操作：挂在 ServerState 上的工作区开关、插件管理、宿主推送与超时看护。

use std::collections::HashMap;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::RunningInstance;
use cogx_core::Token;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::EventName;
use cogx_core::contract::InstanceState;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginView;
use cogx_core::contract::PushFrame;
use cogx_core::contract::SourceId;
use cogx_core::contract::StartupMode;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::WorkspaceView;
use cogx_core::identity::TokenIdentity;
use cogx_core::plugin_domain;
use cogx_core::time::elapsed_ms_since;
use serde_json::Value;
use serde_json::json;

use super::view::build_plugin_view;
use crate::host::scope::HostScope;
use crate::state::HostConnection;
use crate::state::PluginAsset;
use crate::state::ServerState;
use crate::window::WindowRequest;
use crate::workspace::WorkspaceRuntime;

/// 启动流程的打开计划：要打开的工作区顺序与是否显示控制中心。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StartupPlan {
    pub workspace_ids: Vec<WorkspaceId>,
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
            views.push(WorkspaceView::from_record(record, open));
        }
        Ok(views)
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
        let view = WorkspaceView::from_record(&record, false);
        drop(registry);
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
                name: runtime.record.name.clone(),
            });
            self.broadcast_host_event(
                "workspaces-changed",
                json!({ "workspace_id": workspace_id.as_str() }),
            );
            let view = WorkspaceView::from_record(&runtime.record, true);
            return Ok(view);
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
        let runtime = WorkspaceRuntime::load(record.clone(), Arc::clone(&self.mount_sources))?;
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
        if let Some(warning) = runtime.permissions.load_warning() {
            self.logger.log_system(
                "warn",
                Some(&record.workspace_id),
                None,
                "workspace.permissions",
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

        // 随工作区启用的插件自动创建实例；Dock iframe 仍由页面点击懒创建。
        let entries = runtime.entries_snapshot();
        for entry in entries {
            if !entry.enabled || !entry.open_with_workspace {
                continue;
            }
            let plugin_id = entry.plugin_id();
            if let Err(error) = self.open_plugin(workspace_id, &plugin_id) {
                self.logger.log_system(
                    "warn",
                    Some(workspace_id),
                    Some(&plugin_id),
                    "plugin.auto_open",
                    "FAILED",
                    Some(error.to_string().as_str()),
                );
            }
        }
        Ok(WorkspaceView::from_record(&record, true))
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
            let instances = match self.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let mut targets: Vec<(String, PluginMode)> = Vec::new();
            for instance in instances.all() {
                if &instance.workspace_id == workspace_id {
                    targets.push((instance.domain(), instance.mode));
                }
            }
            targets
        };
        for (domain, mode) in targets {
            self.terminate_instance(&domain, None, false, |_| {});
            if mode == PluginMode::Solo {
                self.request_window(WindowRequest::CloseSolo { domain });
            }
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
        Ok(WorkspaceView::from_record(&record, false))
    }

    /// 列出工作区插件：收藏条目按清单顺序在前，未收藏的已安装插件按名称在后。
    pub fn list_plugins(&self, workspace_id: &WorkspaceId) -> anyhow::Result<Vec<PluginView>> {
        let runtime = self.workspace_runtime(workspace_id)?;
        runtime.rescan()?;
        let targets = runtime.ordered_targets();
        let instances = self.instance_states_snapshot();
        let mut views: Vec<PluginView> = Vec::new();
        for target in &targets {
            views.push(build_plugin_view(
                workspace_id,
                &target.plugin_id,
                target.entry.as_ref(),
                target.scanned.as_ref(),
                &instances,
            )?);
        }
        Ok(views)
    }

    /// 收藏或取消收藏插件；取消收藏会结束正在运行的实例。
    pub fn set_plugin_favorite(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        favorited: bool,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        if favorited {
            let source = plugin_id.source()?;
            let plugin_name = plugin_id.plugin_name()?;
            let mut store = match runtime.store.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.add_favorite(source, plugin_name)?;
        } else {
            let removed = {
                let mut store = match runtime.store.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                store.remove_favorite(plugin_id)?
            };
            if removed {
                self.terminate_plugin_instance(workspace_id, plugin_id);
            }
        }
        let view = self.plugin_view(workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        Ok(view)
    }

    /// 启用或禁用插件；禁用会结束正在运行的实例，配置与数据保留。
    pub fn set_plugin_enabled(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        enabled: bool,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let has_entry = {
            let store = match runtime.store.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.entry(plugin_id).is_some()
        };
        if !has_entry {
            return Err(CogxError::new(ErrorCode::NotSupported, "plugin is not favorited").into());
        }
        {
            let mut store = match runtime.store.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.set_enabled(plugin_id, enabled)?;
        }
        if !enabled {
            self.terminate_plugin_instance(workspace_id, plugin_id);
        }
        let view = self.plugin_view(workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        Ok(view)
    }

    /// 打开插件：要求已收藏且已启用；已在运行则直接返回当前实例状态。
    pub fn open_plugin(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        // 插件重启时从磁盘重新加载一次授权记录，并同步存储配额。
        let auth = runtime.permissions.reload_plugin(plugin_id);
        runtime
            .storage
            .set_quota(plugin_id, cogx_core::quota_mb_to_bytes(auth.quota_mb));
        runtime.rescan()?;
        let scanned = match runtime.scanned_plugin(plugin_id) {
            Some(value) => value,
            None => return Err(CogxError::not_found("plugin is not installed").into()),
        };
        let entry = {
            let store = match runtime.store.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.entry(plugin_id).cloned()
        };
        let Some(entry) = entry else {
            return Err(CogxError::new(ErrorCode::NotSupported, "plugin is not favorited").into());
        };
        if !entry.enabled {
            return Err(CogxError::new(ErrorCode::NotSupported, "plugin is disabled").into());
        }
        let source = plugin_id.source()?;
        let domain = plugin_domain(&scanned.plugin_name, &source, workspace_id);
        let mode = entry.default_mode.unwrap_or(scanned.meta.default_mode);
        let window_label = match mode {
            PluginMode::Dock => format!("workspace-{}", workspace_id.as_str()),
            PluginMode::Solo => {
                crate::window::solo_window_label(workspace_id, &scanned.plugin_name)
            }
        };
        let already_running = {
            let instances = match self.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            instances.lookup_by_domain(&domain).is_some()
        };
        if !already_running {
            runtime.storage.initialize_usage(plugin_id)?;
            let registered = self.register_instance(
                workspace_id,
                &source,
                &scanned.plugin_name,
                mode,
                window_label,
            )?;
            {
                let mut assets = match self.plugin_assets.write() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                assets.insert(
                    domain.clone(),
                    PluginAsset {
                        directory: scanned.directory.clone(),
                        meta: scanned.meta.clone(),
                    },
                );
            }
            if self.ready_timeout_secs > 0 {
                spawn_ready_timeout(
                    Arc::clone(self),
                    domain.clone(),
                    registered.token.clone(),
                    self.ready_timeout_secs,
                );
            }
        }
        // Solo 形态交给窗口层创建独立窗口；Dock 形态由主窗 iframe 懒创建。
        if mode == PluginMode::Solo {
            self.request_window(WindowRequest::OpenSolo {
                workspace_id: workspace_id.clone(),
                plugin_id: plugin_id.clone(),
                plugin_name: scanned.plugin_name.clone(),
                domain: domain.clone(),
                title: scanned.meta.title.clone(),
                workspace_root: runtime.root.clone(),
                solo: scanned.meta.solo.clone(),
            });
        }
        let view = self.plugin_view(workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        Ok(view)
    }

    /// 设置插件的源码变化自动重载开关；不影响授权与运行实例。
    pub fn set_plugin_auto_reload(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        auto_reload: bool,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        {
            let mut store = match runtime.store.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.set_auto_reload(plugin_id, auto_reload)?;
        }
        let view = self.plugin_view(workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        Ok(view)
    }

    /// 挂载源登记变化后重新扫描全部已打开工作区并通知宿主前端刷新。
    pub(crate) fn rescan_open_workspaces(&self) {
        let runtimes: Vec<(WorkspaceId, Arc<WorkspaceRuntime>)> = {
            let workspaces = match self.workspaces.read() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let mut items: Vec<(WorkspaceId, Arc<WorkspaceRuntime>)> = Vec::new();
            for (workspace_id, runtime) in workspaces.iter() {
                items.push((workspace_id.clone(), Arc::clone(runtime)));
            }
            items
        };
        for (workspace_id, runtime) in runtimes {
            match runtime.rescan() {
                Ok(()) => self.notify_plugins_changed(&workspace_id),
                Err(error) => self.logger.log_system(
                    "warn",
                    Some(&workspace_id),
                    None,
                    "workspace.plugins",
                    "RESCAN_FAILED",
                    Some(error.to_string().as_str()),
                ),
            }
        }
    }

    /// 结束指定挂载来源在全部工作区里的运行实例（移除挂载源时使用）。
    pub(crate) fn terminate_instances_for_source(&self, source_id: &SourceId) {
        let mut targets: Vec<(WorkspaceId, PluginId)> = Vec::new();
        {
            let instances = match self.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            for instance in instances.all() {
                let matched = match instance.plugin_id.source() {
                    Ok(source) => &source == source_id,
                    Err(_) => false,
                };
                if matched {
                    let pair = (instance.workspace_id.clone(), instance.plugin_id.clone());
                    if !targets.contains(&pair) {
                        targets.push(pair);
                    }
                }
            }
        }
        for (workspace_id, plugin_id) in targets {
            self.terminate_plugin_instance(&workspace_id, &plugin_id);
            self.notify_plugins_changed(&workspace_id);
        }
    }

    /// 关闭插件实例；插件保持启用与收藏状态，下次打开会重新登记实例。
    pub fn close_plugin(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        self.workspace_runtime(workspace_id)?;
        self.terminate_plugin_instance(workspace_id, plugin_id);
        let view = self.plugin_view(workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        Ok(view)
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
        let open = {
            let workspaces = match self.workspaces.read() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            workspaces.contains_key(workspace_id)
        };
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(WorkspaceView::from_record(&record, open))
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

    // 取单个插件的最新视图；找不到时返回 NOT_FOUND。
    fn plugin_view(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        let plugins = self.list_plugins(workspace_id)?;
        for plugin in plugins {
            if &plugin.plugin_id == plugin_id {
                return Ok(plugin);
            }
        }
        Err(CogxError::not_found("plugin not found in workspace").into())
    }

    // 结束指定插件标识对应的运行实例，不存在时静默返回。
    pub(crate) fn terminate_plugin_instance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> Option<RunningInstance> {
        let source = plugin_id.source().ok()?;
        let plugin_name = plugin_id.plugin_name().ok()?;
        let domain = plugin_domain(&plugin_name, &source, workspace_id);
        let terminated = self.terminate_instance(&domain, None, false, |_| {});
        if let Some(instance) = &terminated
            && instance.mode == PluginMode::Solo
        {
            self.request_window(WindowRequest::CloseSolo {
                domain: domain.clone(),
            });
        }
        terminated
    }

    // 记录宿主页面连接编号与作用域，用于按作用域向宿主前端广播状态变化。
    pub fn register_host_connection(
        &self,
        connection_id: cogx_core::contract::PageConnectionId,
        identity: &TokenIdentity,
    ) {
        let scope = match HostScope::from_identity(identity) {
            Some(value) => value,
            None => return,
        };
        let entry = HostConnection {
            connection_id,
            window_label: identity.window_label.clone(),
            scope,
        };
        let mut connections = match self.host_connections.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        connections.insert(connection_id, entry);
    }

    /// 页面连接断开时移除宿主连接登记。
    pub fn remove_host_connection(&self, connection_id: cogx_core::contract::PageConnectionId) {
        let mut connections = match self.host_connections.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        connections.remove(&connection_id);
    }

    /// 按作用域向宿主页面连接广播一条推送帧；无匹配连接时静默跳过。
    pub fn broadcast_host_event(&self, event: &str, data: Value) {
        let event_name = match EventName::parse(event) {
            Ok(value) => value,
            Err(_) => return,
        };
        let frame = PushFrame {
            event: event_name,
            sender: None,
            data: data.clone(),
        };
        let bytes = match frame.encode_frame(&[]) {
            Ok(value) => value,
            Err(_) => return,
        };
        let connections: Vec<HostConnection> = {
            let guard = match self.host_connections.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.values().cloned().collect()
        };
        for connection in connections {
            if !connection.scope.allows_event(event, &data) {
                continue;
            }
            self.send_frame(connection.connection_id, bytes.clone());
        }
    }

    /// 工作区已无任何存活归属窗口与运行实例时，自动卸载运行时并广播关闭状态。
    ///
    /// 仅在接入真实 Tauri 窗口层时启用；通知/确认浮窗归属控制中心，不计入工作区存活。
    pub(crate) fn unload_workspace_if_idle(&self, workspace_id: &WorkspaceId) {
        if !self.has_tauri_window_layer() {
            return;
        }
        let has_runtime = {
            let workspaces = match self.workspaces.read() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            workspaces.contains_key(workspace_id)
        };
        if !has_runtime {
            return;
        }
        if self.has_running_instances(workspace_id) || self.has_live_workspace_windows(workspace_id)
        {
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
            let instances = match self.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            for instance in instances.all() {
                if &instance.workspace_id == workspace_id && instance.window_label == window_label {
                    domains.push(instance.domain());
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

    /// 通知宿主前端当前工作区的插件状态有变化。
    pub(crate) fn notify_plugins_changed(&self, workspace_id: &WorkspaceId) {
        self.broadcast_host_event(
            "plugins-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
    }

    // 把窗口操作发送给窗口层；测试或无窗口环境下忽略。
    pub(crate) fn request_window(&self, request: WindowRequest) {
        let sender = {
            let guard = match self.window_requests.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.clone()
        };
        if let Some(sender) = sender {
            let _ = sender.send(request);
        }
    }

    // 实例表快照：插件域到实例状态的映射，供列表组装脱离实例表锁。
    fn instance_states_snapshot(&self) -> HashMap<String, InstanceState> {
        let instances = match self.instances.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut map = HashMap::new();
        for instance in instances.all() {
            map.insert(instance.domain(), instance.state);
        }
        map
    }
}

// 启动阶段看护：超时未完成内部 ready 握手只记录故障并通知窗口层，不自动关闭插件。
fn spawn_ready_timeout(
    state: Arc<ServerState>,
    domain: String,
    expected_token: Token,
    timeout_secs: u64,
) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(timeout_secs)).await;
        let target = {
            let instances = match state.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            match instances.lookup_by_domain(&domain) {
                Some(instance)
                    if instance.token == expected_token
                        && instance.state == InstanceState::Loading =>
                {
                    Some((
                        instance.workspace_id.clone(),
                        instance.plugin_id.clone(),
                        instance.started_at,
                    ))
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
