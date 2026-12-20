//! 工作区插件管理：列表视图、收藏启停、打开关闭、自动重载、源变更刷新与超时看护。

use std::collections::BTreeSet;
use std::collections::HashMap;
use std::fs;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::TokenIdentity;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::InstanceState;
use cogx_core::contract::PluginConfig;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginReadme;
use cogx_core::contract::PluginView;
use cogx_core::contract::PresetId;
use cogx_core::contract::SourceId;
use cogx_core::contract::WorkspaceId;
use cogx_core::plugin_domain;
use cogx_core::time::now_unix_ms;
use serde_json::Value;
use serde_json::json;

use super::lifecycle::spawn_ready_timeout;
use super::view::InstanceSnapshot;
use super::view::build_plugin_view;
use crate::state::BatchItem;
use crate::state::PluginAsset;
use crate::state::ServerState;
use crate::state::WakePlacement;
use crate::window::WindowRequest;
use crate::workspace::WorkspaceRuntime;

/// 统一唤醒参数：强制形态、承载窗口、预设归属与失败是否弹窗。
#[derive(Debug, Clone, Default)]
pub(crate) struct WakeOptions {
    /// 强制形态；为空按插件配置与令牌表决定。
    pub force_mode: Option<PluginMode>,
    /// 承载窗口标签覆盖；普通槽 Dock 传给主窗或独立预设窗标签。
    pub window_label_override: Option<String>,
    /// 由哪个分屏预设启动。
    pub preset_id: Option<PresetId>,
    /// 失败时是否弹宿主通知窗。
    pub notify_failure: bool,
    /// 已运行时是否聚焦当前所在位置。
    pub focus_when_running: bool,
}

impl ServerState {
    /// 列出工作区插件：收藏条目按清单顺序在前，未收藏的已安装插件按名称在后。
    pub fn list_plugins(&self, workspace_id: &WorkspaceId) -> anyhow::Result<Vec<PluginView>> {
        let runtime = self.workspace_runtime(workspace_id)?;
        runtime.rescan()?;
        let targets = runtime.ordered_targets();
        let instances = self.instance_states_snapshot();
        let mut views: Vec<PluginView> = Vec::new();
        for target in &targets {
            let auth = runtime.permissions.read_record(&target.plugin_id);
            views.push(build_plugin_view(
                workspace_id,
                &target.plugin_id,
                target.entry.as_ref(),
                target.scanned.as_ref(),
                &instances,
                &runtime.root,
                &auth,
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

    /// 打开插件：要求已收藏且已启用；已在运行则按当前所在位置聚焦。
    pub fn open_plugin(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        let options = WakeOptions {
            focus_when_running: true,
            notify_failure: true,
            ..WakeOptions::default()
        };
        self.open_plugin_internal(workspace_id, plugin_id, options)
    }

    /// 统一唤醒核心：失败时按参数决定是否弹宿主通知窗。
    pub(crate) fn open_plugin_internal(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        options: WakeOptions,
    ) -> anyhow::Result<PluginView> {
        let result = self.open_plugin_inner(workspace_id, plugin_id, &options);
        if options.notify_failure
            && let Err(error) = &result
        {
            self.notify_plugin_wake_failed(workspace_id, plugin_id, error);
        }
        result
    }

    // 唤醒核心实现：预检、运行中聚焦、按令牌表参数登记实例并唤起展示面。
    fn open_plugin_inner(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        options: &WakeOptions,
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
        // Weblet 只能是独立窗口形态；显式指定 Dock 时拒绝。
        let mode = match options.force_mode {
            Some(PluginMode::Dock) if is_weblet => {
                return Err(
                    CogxError::invalid_argument("weblet plugin can only run as solo").into(),
                );
            }
            Some(force) => force,
            None if is_weblet => PluginMode::Solo,
            None => default_mode_override.unwrap_or(scanned.meta.default_mode),
        };
        let window_label = match mode {
            PluginMode::Solo => {
                if is_weblet {
                    crate::window::weblet_window_label(workspace_id, &scanned.plugin_name)
                } else {
                    crate::window::solo_window_label(workspace_id, &scanned.plugin_name)
                }
            }
            PluginMode::Dock => match &options.window_label_override {
                Some(label) => label.clone(),
                None => cogx_core::address::workspace_label(workspace_id),
            },
        };
        let existing = {
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.find_by_domain(&domain).map(|(_, item)| item)
        };
        let already_running = existing.is_some();
        let mut focus_preset = false;
        if already_running && options.focus_when_running {
            if let Some(preset_id) = existing.as_ref().and_then(|item| item.preset_id.clone()) {
                self.request_window(WindowRequest::FocusPreset {
                    workspace_id: workspace_id.clone(),
                    preset_id: preset_id.clone(),
                });
                self.notify_preset_focus(workspace_id, &preset_id);
                focus_preset = true;
            } else if existing.as_ref().and_then(|item| item.plugin_mode) == Some(PluginMode::Dock)
            {
                self.request_window(WindowRequest::OpenWorkspace {
                    workspace_id: workspace_id.clone(),
                    name: self.workspace_display_name(workspace_id),
                });
            }
        }
        if !already_running {
            runtime.storage.initialize_usage(plugin_id)?;
            // 启动前从磁盘重新读取授权与配额，写入内存令牌项。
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
            if let Some(preset_id) = &options.preset_id {
                let mut tokens = match self.tokens.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                tokens.update_entry(&registered.token, |entry| {
                    entry.preset_id = Some(preset_id.clone());
                });
            }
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
        if !already_running {
            self.spawn_memory_baseline(&domain);
        }
        // Solo 形态交给窗口层创建独立窗口；Dock 形态由前端 iframe 懒创建。
        if mode == PluginMode::Solo && !focus_preset {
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

    // 把启动位置换算成唤醒参数：普通槽取承载窗口并强制 Dock，Solo 槽强制 Solo。
    pub(crate) fn placement_wake_options(
        &self,
        workspace_id: &WorkspaceId,
        placement: &WakePlacement,
    ) -> anyhow::Result<WakeOptions> {
        match placement {
            WakePlacement::Default => Ok(WakeOptions::default()),
            WakePlacement::PresetPanel { preset_id } => {
                let found = {
                    let tokens = match self.tokens.lock() {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    tokens.find_capability(
                        workspace_id,
                        &cogx_core::identity::HostCapability::Preset(preset_id.clone()),
                    )
                };
                let Some((_, entry)) = found else {
                    return Err(CogxError::not_found("preset is not open").into());
                };
                let window_label = if entry.embedded {
                    cogx_core::address::workspace_label(workspace_id)
                } else {
                    cogx_core::address::preset_window_label(workspace_id, preset_id)
                };
                Ok(WakeOptions {
                    force_mode: Some(PluginMode::Dock),
                    window_label_override: Some(window_label),
                    preset_id: Some(preset_id.clone()),
                    notify_failure: false,
                    focus_when_running: false,
                })
            }
            WakePlacement::PresetSolo { preset_id } => Ok(WakeOptions {
                force_mode: Some(PluginMode::Solo),
                window_label_override: None,
                preset_id: Some(preset_id.clone()),
                notify_failure: false,
                focus_when_running: false,
            }),
        }
    }

    /// 批量启动队列执行单项唤醒：新登记返回 true（等待 ready），已运行或失败返回 false。
    pub(crate) fn start_batch_wake(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        item: &BatchItem,
    ) -> bool {
        let already_running = {
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            tokens.find_plugin(workspace_id, &item.plugin_id).is_some()
        };
        if already_running {
            return false;
        }
        let options = match self.placement_wake_options(workspace_id, &item.placement) {
            Ok(value) => value,
            Err(error) => {
                self.logger.log_system(
                    "warn",
                    Some(workspace_id),
                    Some(&item.plugin_id),
                    "plugin.batch",
                    "SKIPPED",
                    Some(error.to_string().as_str()),
                );
                return false;
            }
        };
        match self.open_plugin_internal(workspace_id, &item.plugin_id, options) {
            Ok(_) => true,
            Err(error) => {
                self.logger.log_system(
                    "warn",
                    Some(workspace_id),
                    Some(&item.plugin_id),
                    "plugin.batch",
                    "FAILED",
                    Some(error.to_string().as_str()),
                );
                false
            }
        }
    }

    // 插件唤醒失败时弹宿主通知窗说明原因；无窗口层时静默。
    pub(super) fn notify_plugin_wake_failed(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        error: &anyhow::Error,
    ) {
        if !self.has_window_layer() {
            return;
        }
        let notification_id = self.next_notification_id();
        let source_label = format!(
            "{} · {}",
            self.workspace_display_name(workspace_id),
            plugin_id.as_str()
        );
        self.request_window(WindowRequest::OpenNotification {
            notification_id,
            workspace_id: workspace_id.clone(),
            plugin_id: plugin_id.clone(),
            title: "插件无法启动".to_string(),
            body: error.to_string(),
            source_label,
        });
    }

    /// 设置导航栏用户覆盖开关；写入 plugins.json，并向运行中的页面即时推送挂载或卸载。
    pub fn set_plugin_navbar(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        navbar: bool,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        {
            let mut store = match runtime.store.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.set_navbar(plugin_id, navbar)?;
        }
        let view = self.plugin_view(workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        crate::injection::push_navbar_change(self, workspace_id, plugin_id, navbar);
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

    /// 设置插件是否随工作区启动自动打开；写盘后通知前端刷新。
    pub fn set_plugin_open_with_workspace(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        open_with_workspace: bool,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        {
            let mut store = match runtime.store.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.set_open_with_workspace(plugin_id, open_with_workspace)?;
        }
        let view = self.plugin_view(workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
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
            let mut store = match runtime.store.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            store.set_default_mode(plugin_id, mode)?;
        }
        let view = self.plugin_view(workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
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
        let config = cogx_core::effective_config(&runtime.root, plugin_id, &schema);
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
        let saved = cogx_core::save_config(&runtime.root, plugin_id, &scanned.meta.config, values)?;
        self.push_config_update(workspace_id, plugin_id, &saved);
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
            let tokens = match self.tokens.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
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
        fs::create_dir_all(&backup_root).map_err(|error| {
            CogxError::internal(format!(
                "failed to create backup directory {}: {error}",
                backup_root.display()
            ))
        })?;
        let backup_dir =
            allocate_backup_directory(&backup_root, now_unix_ms(), &scanned.meta.version);
        cogx_core::file::copy_directory_tree(&scanned.directory, &backup_dir)?;
        fs::remove_dir_all(&scanned.directory).map_err(|error| {
            CogxError::internal(format!(
                "failed to remove plugin directory {}: {error}",
                scanned.directory.display()
            ))
        })?;
        {
            let mut store = match runtime.store.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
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
            Some(format!("backup={}", backup_dir.display()).as_str()),
        );
        self.notify_plugins_changed(workspace_id);
        Ok(())
    }

    // 取单个插件的最新视图；找不到时返回 NOT_FOUND。
    pub(super) fn plugin_view(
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
    fn instance_states_snapshot(&self) -> HashMap<String, InstanceSnapshot> {
        let tokens = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut map = HashMap::new();
        for entry in tokens.plugin_instances() {
            let Some(domain) = entry.domain() else {
                continue;
            };
            map.insert(
                domain,
                InstanceSnapshot {
                    state: entry.state.unwrap_or(InstanceState::Loading),
                    mode: entry.plugin_mode,
                    preset_id: entry.preset_id.clone(),
                },
            );
        }
        map
    }
}

// 分配备份目录 `<时间戳>_<版本>`；同毫秒重名时追加序号。
fn allocate_backup_directory(
    root: &std::path::Path,
    now_ms: i64,
    version: &str,
) -> std::path::PathBuf {
    let base = format!("{now_ms}_{version}");
    let mut candidate = root.join(&base);
    let mut suffix = 1u32;
    while candidate.exists() {
        candidate = root.join(format!("{base}-{suffix}"));
        suffix = suffix.saturating_add(1);
    }
    candidate
}
