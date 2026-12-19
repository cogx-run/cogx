//! 工作区插件管理：列表视图、收藏启停、打开关闭、自动重载、源变更刷新与超时看护。

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::TokenIdentity;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::InstanceState;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginView;
use cogx_core::contract::SourceId;
use cogx_core::contract::WorkspaceId;
use cogx_core::plugin_domain;

use super::lifecycle::spawn_ready_timeout;
use super::view::build_plugin_view;
use crate::state::PluginAsset;
use crate::state::ServerState;
use crate::window::WindowRequest;
use crate::workspace::WorkspaceRuntime;

impl ServerState {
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
        let source = plugin_id.source()?;
        if source.is_built_in() {
            if runtime.scanned_plugin(plugin_id).is_none() {
                return Err(CogxError::not_found("plugin is not installed").into());
            }
        } else {
            let has_entry = {
                let store = match runtime.store.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                store
                    .entry(plugin_id)
                    .map(|item| item.favorited)
                    .unwrap_or(false)
            };
            if !has_entry {
                return Err(
                    CogxError::new(ErrorCode::NotSupported, "plugin is not favorited").into(),
                );
            }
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
        let source = plugin_id.source()?;
        let is_built_in = source.is_built_in();
        let (default_mode_override, enabled) = match &entry {
            Some(item) => {
                if !is_built_in && !item.favorited {
                    return Err(
                        CogxError::new(ErrorCode::NotSupported, "plugin is not favorited").into(),
                    );
                }
                (item.default_mode, item.enabled)
            }
            None => {
                if is_built_in {
                    (None, true)
                } else {
                    return Err(
                        CogxError::new(ErrorCode::NotSupported, "plugin is not favorited").into(),
                    );
                }
            }
        };
        if !enabled {
            return Err(CogxError::new(ErrorCode::NotSupported, "plugin is disabled").into());
        }
        let domain = plugin_domain(&scanned.plugin_name, &source, workspace_id);
        let is_weblet = scanned.meta.weblet.is_some();
        // Weblet 只能是独立窗口形态，忽略默认形态与用户覆盖。
        let mode = if is_weblet {
            PluginMode::Solo
        } else {
            default_mode_override.unwrap_or(scanned.meta.default_mode)
        };
        let window_label = if is_weblet {
            crate::window::weblet_window_label(workspace_id, &scanned.plugin_name)
        } else {
            match mode {
                PluginMode::Dock => cogx_core::address::workspace_label(workspace_id),
                PluginMode::Solo => {
                    crate::window::solo_window_label(workspace_id, &scanned.plugin_name)
                }
            }
        };
        let already_running = {
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.find_by_domain(&domain).is_some()
        };
        if !already_running {
            runtime.storage.initialize_usage(plugin_id)?;
            // 插件令牌准备时读取授权文件到内存令牌项，并同步存储配额；未运行插件不占授权内存。
            let auth = runtime.permissions.read_record(plugin_id);
            runtime
                .storage
                .set_quota(plugin_id, cogx_core::quota_mb_to_bytes(auth.quota_mb));
            let registered = self.register_instance(
                workspace_id,
                &source,
                &scanned.plugin_name,
                mode,
                window_label,
                auth,
            )?;
            self.logger.log_startup(
                "info",
                workspace_id,
                plugin_id,
                "token_ready",
                cogx_core::time::elapsed_ms_since(registered.started_at),
                None,
            );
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
                weblet: scanned.meta.weblet.clone(),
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
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            for entry in tokens.plugin_instances() {
                let matched = entry.source.as_ref() == Some(source_id);
                if !matched {
                    continue;
                }
                let (Some(workspace_id), Some(plugin_id)) =
                    (entry.workspace_id.clone(), entry.plugin_id())
                else {
                    continue;
                };
                let pair = (workspace_id, plugin_id);
                if !targets.contains(&pair) {
                    targets.push(pair);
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
        let import_guard = match runtime.import_lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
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
            let mut store = match runtime.store.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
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
        drop(import_guard);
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
    pub(crate) fn terminate_plugin_instance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> Option<TokenIdentity> {
        let source = plugin_id.source().ok()?;
        let plugin_name = plugin_id.plugin_name().ok()?;
        let domain = plugin_domain(&plugin_name, &source, workspace_id);
        let terminated = self.terminate_instance(&domain, None, false, |_| {});
        if let Some(instance) = &terminated
            && instance.plugin_mode == Some(PluginMode::Solo)
        {
            self.request_window(WindowRequest::CloseSolo {
                domain: domain.clone(),
            });
        }
        terminated
    }

    // 令牌表快照：插件域到实例状态的映射，供列表组装脱离令牌表锁。
    fn instance_states_snapshot(&self) -> HashMap<String, InstanceState> {
        let tokens = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut map = HashMap::new();
        for entry in tokens.plugin_instances() {
            let Some(domain) = entry.domain() else {
                continue;
            };
            map.insert(domain, entry.state.unwrap_or(InstanceState::Loading));
        }
        map
    }
}
