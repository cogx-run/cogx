//! 工作区运行时与宿主插件操作。
//!
//! 工作区打开时加载 `plugins.json`、扫描本地插件并初始化存储服务；
//! 插件实例按需创建，单例约束由实例表以插件域为键保证。

use std::collections::HashMap;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;

use cogx_core::CogxError;
use cogx_core::PluginStore;
use cogx_core::RunningInstance;
use cogx_core::Token;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::EventName;
use cogx_core::contract::InstanceState;
use cogx_core::contract::PluginEntry;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginView;
use cogx_core::contract::PushFrame;
use cogx_core::contract::SourceId;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::WorkspaceRecord;
use cogx_core::contract::WorkspaceView;
use cogx_core::plugin::ScannedPlugin;
use cogx_core::plugin::scan_plugins;
use cogx_core::plugin_domain;
use cogx_core::storage::StorageService;
use cogx_core::time::elapsed_ms_since;
use serde_json::Value;
use serde_json::json;

use crate::state::PluginAsset;
use crate::state::ServerState;
use crate::window::WindowRequest;

/// 一个已打开工作区的运行时状态：收藏清单、扫描目录与存储服务。
pub struct WorkspaceRuntime {
    /// 全局登记表里的工作区记录。
    pub record: WorkspaceRecord,
    /// 工作区根目录。
    pub root: PathBuf,
    /// `.cogx/plugins/` 扫描根。
    pub plugins_root: PathBuf,
    /// `plugins.json` 内存镜像。
    pub store: Mutex<PluginStore>,
    /// 本地扫描结果，按插件标识索引。
    pub scanned: RwLock<HashMap<PluginId, ScannedPlugin>>,
    /// 该工作区的存储服务。
    pub storage: StorageService,
}

impl WorkspaceRuntime {
    /// 加载工作区运行时：读取收藏清单、扫描插件并初始化存储占用计数。
    pub fn load(record: WorkspaceRecord) -> anyhow::Result<Arc<Self>> {
        let root = PathBuf::from(&record.path);
        let plugins_root = root.join(".cogx").join("plugins");
        let store_path = root.join(".cogx").join("plugins.json");
        let runtime = Arc::new(Self {
            record,
            root: root.clone(),
            plugins_root,
            store: Mutex::new(PluginStore::load(store_path)),
            scanned: RwLock::new(HashMap::new()),
            storage: StorageService::new(root.join(".cogx").join("storage")),
        });
        runtime.rescan()?;
        for plugin_id in runtime.scanned_plugin_ids() {
            runtime.storage.initialize_usage(&plugin_id)?;
        }
        Ok(runtime)
    }

    /// 重新扫描本地插件目录；目录变动（手写新插件）在下一次调用时可见。
    pub fn rescan(&self) -> anyhow::Result<()> {
        let plugins = scan_plugins(&self.plugins_root)?;
        let mut next: HashMap<PluginId, ScannedPlugin> = HashMap::new();
        for plugin in plugins {
            let plugin_id = PluginId::from_parts(&SourceId::local(), &plugin.plugin_name);
            next.insert(plugin_id, plugin);
        }
        let mut scanned = match self.scanned.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *scanned = next;
        Ok(())
    }

    /// 取指定插件标识对应的扫描结果快照。
    pub fn scanned_plugin(&self, plugin_id: &PluginId) -> Option<ScannedPlugin> {
        let scanned = match self.scanned.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        scanned.get(plugin_id).cloned()
    }

    // 列出当前扫描到的全部插件标识。
    pub fn scanned_plugin_ids(&self) -> Vec<PluginId> {
        let scanned = match self.scanned.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        scanned.keys().cloned().collect()
    }

    // 复制一份扫描结果，供组装列表时脱离读锁使用。
    pub fn scanned_snapshot(&self) -> HashMap<PluginId, ScannedPlugin> {
        let scanned = match self.scanned.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        scanned.clone()
    }

    // 复制一份收藏条目，避免在实例表加锁期间持有清单锁。
    pub fn entries_snapshot(&self) -> Vec<PluginEntry> {
        let store = match self.store.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        store.entries().to_vec()
    }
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
            self.request_window(WindowRequest::OpenWorkspace {
                workspace_id: workspace_id.clone(),
                name: runtime.record.name.clone(),
            });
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
        let runtime = WorkspaceRuntime::load(record.clone())?;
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
        let domains = {
            let instances = match self.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let mut domains = Vec::new();
            for instance in instances.all() {
                if &instance.workspace_id == workspace_id {
                    domains.push(instance.domain());
                }
            }
            domains
        };
        for domain in domains {
            self.terminate_instance(&domain, None, false, |_| {});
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
        let entries = runtime.entries_snapshot();
        let scanned = runtime.scanned_snapshot();
        let instances = self.instance_states_snapshot();
        let mut views: Vec<PluginView> = Vec::new();
        let mut seen: HashSet<PluginId> = HashSet::new();
        for entry in &entries {
            let plugin_id = entry.plugin_id();
            seen.insert(plugin_id.clone());
            views.push(build_plugin_view(
                workspace_id,
                &plugin_id,
                Some(entry),
                scanned.get(&plugin_id),
                &instances,
            )?);
        }
        let mut extra: Vec<&ScannedPlugin> = Vec::new();
        for (plugin_id, plugin) in &scanned {
            if !seen.contains(plugin_id) {
                extra.push(plugin);
            }
        }
        extra.sort_by(|left, right| left.plugin_name.cmp(&right.plugin_name));
        for plugin in extra {
            let plugin_id = PluginId::from_parts(&SourceId::local(), &plugin.plugin_name);
            views.push(build_plugin_view(
                workspace_id,
                &plugin_id,
                None,
                Some(plugin),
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
        let domain = plugin_domain(&scanned.plugin_name, &SourceId::local(), workspace_id);
        let already_running = {
            let instances = match self.instances.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            instances.lookup_by_domain(&domain).is_some()
        };
        if !already_running {
            runtime.storage.initialize_usage(plugin_id)?;
            let registered = self.register_local_instance(
                workspace_id,
                &scanned.plugin_name,
                PluginMode::Dock,
                format!("workspace-{}", workspace_id.as_str()),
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
        let view = self.plugin_view(workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        Ok(view)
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
    fn terminate_plugin_instance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> Option<RunningInstance> {
        let source = plugin_id.source().ok()?;
        let plugin_name = plugin_id.plugin_name().ok()?;
        let domain = plugin_domain(&plugin_name, &source, workspace_id);
        self.terminate_instance(&domain, None, false, |_| {})
    }

    // 记录宿主页面连接编号，用于向宿主前端广播状态变化。
    pub fn register_host_connection(&self, connection_id: cogx_core::contract::PageConnectionId) {
        let mut connections = match self.host_connections.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        connections.insert(connection_id);
    }

    /// 页面连接断开时移除宿主连接登记。
    pub fn remove_host_connection(&self, connection_id: cogx_core::contract::PageConnectionId) {
        let mut connections = match self.host_connections.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        connections.remove(&connection_id);
    }

    /// 向全部宿主页面连接广播一条推送帧；无宿主连接时静默跳过。
    pub fn broadcast_host_event(&self, event: &str, data: Value) {
        let event_name = match EventName::parse(event) {
            Ok(value) => value,
            Err(_) => return,
        };
        let frame = PushFrame {
            event: event_name,
            sender: None,
            data,
        };
        let bytes = match frame.encode_frame(&[]) {
            Ok(value) => value,
            Err(_) => return,
        };
        let connections: Vec<cogx_core::contract::PageConnectionId> = {
            let guard = match self.host_connections.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.iter().copied().collect()
        };
        for connection in connections {
            self.send_frame(connection, bytes.clone());
        }
    }

    // 通知宿主前端当前工作区的插件状态有变化。
    fn notify_plugins_changed(&self, workspace_id: &WorkspaceId) {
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

    /// 收集启动时需要自动打开的工作区短 ID。
    pub fn startup_workspace_ids(&self) -> Vec<WorkspaceId> {
        let registry = match self.workspace_registry.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut ids = Vec::new();
        for record in registry.records() {
            if record.open_on_startup {
                ids.push(record.workspace_id.clone());
            }
        }
        ids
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

// 由扫描结果与收藏条目拼装插件视图。
fn build_plugin_view(
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    entry: Option<&PluginEntry>,
    scanned: Option<&ScannedPlugin>,
    instances: &HashMap<String, InstanceState>,
) -> anyhow::Result<PluginView> {
    let source = match entry {
        Some(item) => item.source.clone(),
        None => plugin_id.source()?,
    };
    let plugin_name = match entry {
        Some(item) => item.plugin_name.clone(),
        None => plugin_id.plugin_name()?,
    };
    let domain = plugin_domain(&plugin_name, &source, workspace_id);
    let state = instances.get(&domain).copied();
    let installed = scanned.is_some();
    let favorited = entry.is_some();
    let enabled = entry.map(|item| item.enabled).unwrap_or(false);
    let title = match scanned {
        Some(plugin) => plugin.meta.title.clone(),
        None => plugin_name.as_str().to_string(),
    };
    let description = scanned
        .map(|plugin| plugin.meta.description.clone())
        .unwrap_or_default();
    let version = scanned
        .map(|plugin| plugin.meta.version.clone())
        .unwrap_or_else(|| "0.0.0".to_string());
    let icon = scanned.and_then(|plugin| plugin.meta.icon.clone());
    let default_mode = entry
        .and_then(|item| item.default_mode)
        .or_else(|| scanned.map(|plugin| plugin.meta.default_mode))
        .unwrap_or(PluginMode::Dock);
    Ok(PluginView {
        plugin_id: plugin_id.clone(),
        source,
        plugin_name,
        title,
        description,
        version,
        icon,
        default_mode,
        installed,
        favorited,
        enabled,
        running: state.is_some(),
        state,
        domain,
    })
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
