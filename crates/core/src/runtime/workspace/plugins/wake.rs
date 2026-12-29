//! 插件唤醒：预检、令牌登记、承载位置推导、批量启动、超时看护与失败通知。

use super::WakeOptions;
use crate::CogxError;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginView;
use crate::contract::WorkspaceId;
use crate::lock_recover;
use crate::runtime::state::BatchItem;
use crate::runtime::state::CoreRuntime;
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

    // 唤醒核心实现：预检、运行中聚焦、按统一启动步骤登记实例并唤起展示面。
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
        let runnable = self.inspect_runnable_plugin(&probe_runtime, workspace_id, plugin_id)?;
        let domain = runnable.domain;
        let scanned = runnable.scanned;
        // 运行状态以内存令牌表为准：已运行只聚焦实际承载位置，不重新登记实例。
        let existing = {
            let tokens = lock_recover(&self.tokens);
            tokens.find_by_domain(&domain).map(|(_, item)| item)
        };
        if let Some(entry) = existing {
            if options.focus_when_running {
                self.focus_running_plugin(
                    workspace_id,
                    plugin_id,
                    &probe_runtime,
                    &scanned,
                    &entry,
                );
            }
            return self.build_plugin_view_for(&probe_runtime, workspace_id, plugin_id);
        }
        let default_mode_override = runnable.entry.as_ref().and_then(|item| item.default_mode);
        let mode = self.resolve_plugin_mode(
            options.force_mode,
            default_mode_override,
            scanned.meta.default_mode,
            None,
            runnable.is_weblet,
        )?;
        let wallpaper_display_id = if mode == PluginMode::Wallpaper {
            Some(Self::resolve_wallpaper_display(
                options.wallpaper_display_id.as_deref(),
                None,
            )?)
        } else {
            None
        };
        let window_label = self.resolve_plugin_window_label(
            workspace_id,
            plugin_id,
            mode,
            runnable.is_weblet,
            options.window_label_override.as_deref(),
            wallpaper_display_id.as_deref(),
        )?;
        let source = plugin_id.source()?;
        // 运行时加载策略：Dock 插件在主窗未打开时必须唤醒主窗（含运行时已由 Solo 预加载的情况）；
        // 主窗已打开时直接复用；Solo 与 Wallpaper 只加载运行时、不唤醒主窗。
        let needs_workspace_window =
            mode == PluginMode::Dock && (!runtime_loaded || !self.is_workspace_open(workspace_id));
        let runtime = if needs_workspace_window {
            self.open_workspace(workspace_id)?;
            self.workspace_runtime(workspace_id)?
        } else if runtime_loaded {
            probe_runtime
        } else {
            self.ensure_workspace_runtime_loaded(workspace_id)?
        };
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
        self.apply_instance_scope(
            &registered.token,
            options.preset_id.as_ref(),
            wallpaper_display_id.as_deref(),
        );
        self.finish_instance_launch(
            workspace_id,
            plugin_id,
            &domain,
            &scanned,
            &registered.token,
            registered.launch_id,
            registered.started_at,
        );
        self.present_plugin_instance(
            workspace_id,
            plugin_id,
            &runtime,
            &scanned,
            mode,
            options.preset_id.as_ref(),
            &domain,
            wallpaper_display_id.as_deref(),
            registered.launch_id,
            true,
        );
        let view = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        Ok(view)
    }

    // 已运行实例聚焦：按令牌表记录的实际形态与归属派发聚焦动作，不重新创建实例。
    fn focus_running_plugin(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        runtime: &crate::runtime::workspace::WorkspaceRuntime,
        scanned: &crate::plugin::ScannedPlugin,
        entry: &crate::identity::TokenIdentity,
    ) {
        if let Some(preset_id) = entry.preset_id().cloned() {
            // 独立预设窗由窗口层聚焦；嵌入式预设由窗口层在找不到预设窗时推送 preset-focus。
            self.request_window(WindowRequest::FocusPreset {
                workspace_id: workspace_id.clone(),
                preset_id,
            });
            return;
        }
        match entry.plugin_mode() {
            Some(PluginMode::Solo) => {
                if let (Some(domain), Some(launch_id)) = (entry.domain(), entry.launch_id()) {
                    self.request_plugin_presentation(
                        workspace_id,
                        plugin_id,
                        runtime,
                        scanned,
                        PluginMode::Solo,
                        domain.as_str(),
                        None,
                        launch_id,
                    );
                }
            }
            Some(PluginMode::Dock) => {
                self.request_window(WindowRequest::OpenWorkspace {
                    workspace_id: workspace_id.clone(),
                    name: self.workspace_display_name(workspace_id),
                });
                self.ensure_plugin_tab(workspace_id, plugin_id, &scanned.meta.title, true);
            }
            _ => {}
        }
    }

    /// 把启动位置换算成插件启动参数：普通槽取承载窗口并强制 Dock，Solo 槽强制 Solo。
    pub(crate) fn wake_options_for_placement(
        &self,
        workspace_id: &WorkspaceId,
        placement: &WakePlacement,
        notify_failure: bool,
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
                    notify_failure,
                    focus_when_running: false,
                    wallpaper_display_id: None,
                    preserve_presentation: false,
                })
            }
            WakePlacement::PresetSolo { preset_id } => Ok(WakeOptions {
                force_mode: Some(PluginMode::Solo),
                window_label_override: None,
                preset_id: Some(preset_id.clone()),
                notify_failure,
                focus_when_running: false,
                wallpaper_display_id: None,
                preserve_presentation: false,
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
        let options = match self.wake_options_for_placement(workspace_id, &item.placement, false) {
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
