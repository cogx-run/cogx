//! 插件唤醒：预检、令牌登记、承载位置推导、批量启动、超时看护与失败通知。

use super::super::lifecycle::spawn_ready_timeout;
use super::WakeOptions;
use crate::CogxError;
use crate::contract::ErrorCode;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginView;
use crate::contract::WorkspaceId;
use crate::lock_recover;
use crate::plugin_domain;
use crate::runtime::state::BatchItem;
use crate::runtime::state::CoreRuntime;
use crate::runtime::state::PluginAsset;
use crate::runtime::state::WakePlacement;
use crate::runtime::window_request::WindowRequest;

impl CoreRuntime {
    /// 打开插件：要求已添加到工作区且已启用；已在运行则按当前所在位置聚焦。
    pub fn open_plugin(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        self.open_plugin_with_mode(workspace_id, plugin_id, None)
    }

    /// 打开插件并按需强制指定运行形态；缺省沿用插件默认形态。
    pub fn open_plugin_with_mode(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        mode: Option<PluginMode>,
    ) -> anyhow::Result<PluginView> {
        let options = WakeOptions {
            force_mode: mode,
            focus_when_running: true,
            notify_failure: true,
            ..WakeOptions::default()
        };
        let view = self.open_plugin_internal(workspace_id, plugin_id, options)?;
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.lifecycle",
            "OPENED",
            None,
        );
        Ok(view)
    }

    /// 统一唤醒核心：失败时按参数决定是否弹宿主通知窗。
    pub fn open_plugin_internal(
        &self,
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
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        options: &WakeOptions,
    ) -> anyhow::Result<PluginView> {
        // 未打开的工作区先用磁盘数据运行时完成预检，再按运行形态决定是否加载运行时与唤醒主窗。
        let (probe_runtime, runtime_loaded) = match self.workspace_runtime(workspace_id) {
            Ok(runtime) => (runtime, true),
            Err(_) => (self.workspace_data_runtime(workspace_id)?, false),
        };
        probe_runtime.rescan()?;
        let scanned = match probe_runtime.scanned_plugin(plugin_id) {
            Some(value) => value,
            None => return Err(CogxError::not_found("plugin is not installed").into()),
        };
        let runtime = probe_runtime;
        let entry = {
            let store = lock_recover(&runtime.store);
            store.entry(plugin_id).cloned()
        };
        let source = plugin_id.source()?;
        let is_built_in = source.is_built_in();
        let (default_mode_override, enabled) = match &entry {
            Some(item) => {
                if !is_built_in && !item.added {
                    return Err(
                        CogxError::new(ErrorCode::NotSupported, "plugin is not added").into(),
                    );
                }
                (item.default_mode, item.enabled)
            }
            None => {
                if is_built_in {
                    (None, true)
                } else {
                    return Err(
                        CogxError::new(ErrorCode::NotSupported, "plugin is not added").into(),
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
            Some(PluginMode::Wallpaper) if is_weblet => {
                return Err(CogxError::invalid_argument(
                    "weblet plugin cannot run in wallpaper mode",
                )
                .into());
            }
            Some(force) => force,
            None if is_weblet => PluginMode::Solo,
            None => default_mode_override.unwrap_or(scanned.meta.default_mode),
        };
        let window_label = match mode {
            PluginMode::Solo => {
                if is_weblet {
                    crate::address::weblet_window_label(workspace_id, plugin_id)
                } else {
                    crate::address::solo_window_label(workspace_id, plugin_id)
                }
            }
            PluginMode::Dock => match &options.window_label_override {
                Some(label) => label.clone(),
                None => crate::address::workspace_label(workspace_id),
            },
            PluginMode::Wallpaper => {
                let Some(display_id) = options.wallpaper_display_id.as_deref() else {
                    return Err(CogxError::invalid_argument(
                        "wallpaper display is required for wallpaper mode",
                    )
                    .into());
                };
                crate::address::wallpaper_window_label(display_id)
            }
        };
        // 运行时加载策略：Dock 插件在主窗未打开时必须唤醒主窗（含运行时已由 Solo 预加载的情况）；
        // 主窗已打开时直接复用；Solo 与 Wallpaper 只加载运行时、不唤醒主窗。
        let needs_workspace_window =
            mode == PluginMode::Dock && (!runtime_loaded || !self.is_workspace_open(workspace_id));
        let runtime = if needs_workspace_window {
            self.open_workspace(workspace_id)?;
            self.workspace_runtime(workspace_id)?
        } else if runtime_loaded {
            runtime
        } else {
            self.ensure_workspace_runtime_loaded(workspace_id)?
        };
        let existing = {
            let tokens = lock_recover(&self.tokens);
            tokens.find_by_domain(&domain).map(|(_, item)| item)
        };
        let already_running = existing.is_some();
        let mut focus_preset = false;
        if already_running && options.focus_when_running {
            if let Some(preset_id) = existing.as_ref().and_then(|item| item.preset_id().cloned()) {
                // 独立预设窗由窗口层聚焦；嵌入式预设由窗口层在找不到预设窗时推送 preset-focus。
                self.request_window(WindowRequest::FocusPreset {
                    workspace_id: workspace_id.clone(),
                    preset_id,
                });
                focus_preset = true;
            } else if existing.as_ref().and_then(|item| item.plugin_mode())
                == Some(PluginMode::Dock)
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
                .set_quota(plugin_id, crate::quota_mb_to_bytes(auth.quota_mb));
            let config = crate::effective_config(&runtime.root, plugin_id, &scanned.meta.config);
            let registered = self.register_instance(
                workspace_id,
                &source,
                &scanned.plugin_name,
                mode,
                window_label,
                auth,
            )?;
            self.update_plugin_config(workspace_id, plugin_id, config);
            if options.preset_id.is_some() || options.wallpaper_display_id.is_some() {
                let mut tokens = lock_recover(&self.tokens);
                tokens.update_entry(&registered.token, |entry| {
                    if let Some(plugin) = entry.as_plugin_mut() {
                        if let Some(preset_id) = &options.preset_id {
                            plugin.preset_id = Some(preset_id.clone());
                        }
                        if let Some(display_id) = &options.wallpaper_display_id {
                            plugin.display_id = Some(display_id.clone());
                        }
                    }
                });
            }
            self.logger.log_startup(
                "info",
                workspace_id,
                plugin_id,
                "token_ready",
                crate::time::elapsed_ms_since(registered.started_at),
                None,
                registered.started_at,
            );
            {
                let mut assets = self.plugin_resources.assets_mut();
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
                    self,
                    domain.clone(),
                    registered.token.clone(),
                    registered.launch_id,
                    self.ready_timeout_secs,
                );
            }
        }
        if !already_running {
            self.spawn_memory_baseline(&domain);
        }
        // Solo 形态交给窗口层创建独立窗口；Dock 形态由前端 iframe 懒创建。
        if mode == PluginMode::Solo && !focus_preset {
            let launch_id = self
                .with_tokens(|tokens| {
                    tokens
                        .find_by_domain(&domain)
                        .and_then(|(_, entry)| entry.launch_id())
                })
                .unwrap_or(0);
            self.request_window(WindowRequest::OpenSolo {
                workspace_id: workspace_id.clone(),
                plugin_id: plugin_id.clone(),
                plugin_name: scanned.plugin_name.clone(),
                domain: domain.clone(),
                title: scanned.meta.title.clone(),
                workspace_root: runtime.root.clone(),
                solo: scanned.meta.solo.clone(),
                weblet: scanned.meta.weblet.clone(),
                launch_id,
            });
        }
        // 壁纸形态交给窗口层创建/复用桌面层窗口。
        if mode == PluginMode::Wallpaper {
            let launch_id = self
                .with_tokens(|tokens| {
                    tokens
                        .find_by_domain(&domain)
                        .and_then(|(_, entry)| entry.launch_id())
                })
                .unwrap_or(0);
            let display_id = options.wallpaper_display_id.clone().unwrap_or_default();
            self.request_window(WindowRequest::OpenWallpaper {
                workspace_id: workspace_id.clone(),
                display_id,
                title: scanned.meta.title.clone(),
                target: crate::runtime::window_request::WallpaperWindowTarget::Plugin {
                    plugin_id: plugin_id.clone(),
                    domain: domain.clone(),
                    launch_id,
                },
            });
        }
        let view = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
        // Dock 形态且不属于预设的插件由 Rust 打开或激活对应标签页。
        if mode == PluginMode::Dock && options.preset_id.is_none() {
            self.ensure_plugin_tab(
                workspace_id,
                plugin_id,
                &scanned.meta.title,
                !already_running || options.focus_when_running,
            );
        }
        self.notify_plugins_changed(workspace_id);
        Ok(view)
    }

    /// 把启动位置换算成唤醒参数：普通槽取承载窗口并强制 Dock，Solo 槽强制 Solo。
    pub fn placement_wake_options(
        &self,
        workspace_id: &WorkspaceId,
        placement: &WakePlacement,
    ) -> anyhow::Result<WakeOptions> {
        match placement {
            WakePlacement::Default => Ok(WakeOptions::default()),
            WakePlacement::PresetPanel { preset_id } => {
                let found = {
                    let tokens = lock_recover(&self.tokens);
                    tokens.find_capability(
                        workspace_id,
                        &crate::identity::HostCapability::Preset(preset_id.clone()),
                    )
                };
                let Some((_, entry)) = found else {
                    return Err(CogxError::not_found("preset is not open").into());
                };
                let window_label = if entry.embedded() {
                    crate::address::workspace_label(workspace_id)
                } else if let Some(display_id) = entry.display_id() {
                    crate::address::wallpaper_window_label(display_id)
                } else {
                    crate::address::preset_window_label(workspace_id, preset_id)
                };
                Ok(WakeOptions {
                    force_mode: Some(PluginMode::Dock),
                    window_label_override: Some(window_label),
                    preset_id: Some(preset_id.clone()),
                    notify_failure: false,
                    focus_when_running: false,
                    wallpaper_display_id: None,
                })
            }
            WakePlacement::PresetSolo { preset_id } => Ok(WakeOptions {
                force_mode: Some(PluginMode::Solo),
                window_label_override: None,
                preset_id: Some(preset_id.clone()),
                notify_failure: false,
                focus_when_running: false,
                wallpaper_display_id: None,
            }),
        }
    }

    /// 批量启动队列执行单项唤醒：新登记返回 true（等待 ready），已运行或失败返回 false。
    pub fn start_batch_wake(&self, workspace_id: &WorkspaceId, item: &BatchItem) -> bool {
        let already_running = {
            let tokens = lock_recover(&self.tokens);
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

    /// 插件唤醒失败时弹宿主通知窗说明原因；无窗口层时静默。
    pub fn notify_plugin_wake_failed(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        error: &anyhow::Error,
    ) {
        if !self.has_window_layer() {
            return;
        }
        let notification_id = self.next_notification_id();
        let source_label = self.plugin_source_label(workspace_id, plugin_id);
        self.request_window(WindowRequest::OpenNotification {
            notification_id,
            workspace_id: workspace_id.clone(),
            plugin_id: plugin_id.clone(),
            title: String::new(),
            body: error.to_string(),
            source_label,
            host_kind: Some("plugin_wake_failed".to_string()),
        });
    }
}
