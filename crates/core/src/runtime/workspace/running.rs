//! 运行中的插件：实例视图、Solo/Weblet 外观更新、形态切换、出界居中与开发者工具开关。

use std::path::Path;

use crate::CogxError;
use crate::TokenIdentity;
use crate::contract::ErrorCode;
use crate::contract::InstanceState;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginView;
use crate::contract::RunningPluginView;
use crate::contract::SoloMeta;
use crate::contract::SoloWindowState;
use crate::contract::WallpaperMonitor;
use crate::contract::WallpaperTargetKind;
use crate::contract::WorkspaceId;
use crate::window_state::SoloAppearancePatch;
use crate::window_state::load_solo_state;
use crate::window_state::save_solo_state;

use super::WorkspaceRuntime;
use super::plugins::WakeOptions;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use crate::runtime::window_request::WindowRequest;

// 运行中实例的元数据：展示名称、是否 Weblet 与 Solo 默认预设。
struct RunningMeta {
    title: String,
    is_weblet: bool,
    solo: SoloMeta,
}

impl CoreRuntime {
    /// 列出指定工作区全部运行中的插件实例（按插件域稳定排序）。
    pub fn list_running_plugins(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<Vec<RunningPluginView>> {
        let Ok(runtime) = self.workspace_runtime(workspace_id) else {
            return Ok(Vec::new());
        };
        let instances = {
            let tokens = lock_recover(&self.tokens);
            let mut items: Vec<TokenIdentity> = Vec::new();
            for entry in tokens.plugin_instances() {
                if entry.workspace_id() == Some(workspace_id) {
                    items.push(entry);
                }
            }
            items
        };
        let mut views: Vec<RunningPluginView> = Vec::new();
        for entry in &instances {
            views.push(self.build_running_view(&runtime, entry)?);
        }
        Ok(views)
    }

    /// 读取单个运行中插件实例的视图；未运行时返回 NOT_FOUND。
    pub fn running_plugin_view(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<RunningPluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let entry = self.running_identity(workspace_id, plugin_id)?;
        self.build_running_view(&runtime, &entry)
    }

    /// 读取插件 Solo 窗口外观与运行状态：状态始终可用，仅在以 Solo/Weblet 运行时返回实例快照。
    pub fn plugin_window_state(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<(SoloWindowState, Option<RunningPluginView>)> {
        let state = self.plugin_solo_appearance(workspace_id, plugin_id)?;
        let instance = self.running_solo_instance(workspace_id, plugin_id)?;
        Ok((state, instance))
    }

    /// 更新插件 Solo 窗口外观：写盘并实时应用，返回最新状态与可选的 Solo 运行实例快照。
    pub fn update_plugin_window(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        patch: SoloAppearancePatch,
    ) -> anyhow::Result<(SoloWindowState, Option<RunningPluginView>)> {
        let state = self.set_plugin_solo_appearance(workspace_id, plugin_id, patch)?;
        let instance = self.running_solo_instance(workspace_id, plugin_id)?;
        Ok((state, instance))
    }

    /// 按目标模式运行插件：未运行直接启动，已运行同形态聚焦、异形态原子切换，壁纸模式走槽位轮转。
    pub fn run_plugin_mode(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        mode: Option<PluginMode>,
        monitors: &[WallpaperMonitor],
    ) -> anyhow::Result<PluginView> {
        if mode == Some(PluginMode::Wallpaper) {
            self.start_wallpaper_target(
                workspace_id,
                WallpaperTargetKind::Plugin,
                plugin_id.as_str(),
                monitors,
            )?;
            return self.plugin_view(workspace_id, plugin_id);
        }
        let current_mode = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_plugin(workspace_id, plugin_id)
                .and_then(|(_, entry)| entry.plugin_mode())
        };
        if let Some(current) = current_mode {
            if let Some(target) = mode
                && current != target
            {
                return self.switch_plugin_mode(workspace_id, plugin_id, target);
            }
            return self.open_plugin_with_mode(workspace_id, plugin_id, None);
        }
        self.open_plugin_with_mode(workspace_id, plugin_id, mode)
    }

    // 读取当前以 Solo/Weblet 运行的实例快照；未运行或非 Solo 形态返回空。
    fn running_solo_instance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<Option<RunningPluginView>> {
        let entry = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_plugin(workspace_id, plugin_id)
                .filter(|(_, entry)| entry.plugin_mode() == Some(PluginMode::Solo))
                .map(|(_, entry)| entry)
        };
        let Some(entry) = entry else {
            return Ok(None);
        };
        let runtime = self.workspace_runtime(workspace_id)?;
        Ok(Some(self.build_running_view(&runtime, &entry)?))
    }

    /// 读取插件 Solo 窗口外观与几何状态；未安装报错，未保存时按 meta 预设兜底。
    pub fn plugin_solo_appearance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<SoloWindowState> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let scanned = runtime
            .scanned_plugin(plugin_id)
            .ok_or_else(|| CogxError::not_found("plugin is not installed"))?;
        let is_weblet = scanned.meta.weblet.is_some();
        Ok(effective_solo_state(
            &runtime.root,
            plugin_id,
            &scanned.meta.solo,
            is_weblet,
        ))
    }

    /// 更新插件 Solo 窗口外观（运行与否均可）：写盘并在运行中 Solo 实例上实时应用。
    pub fn set_plugin_solo_appearance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        patch: SoloAppearancePatch,
    ) -> anyhow::Result<SoloWindowState> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let scanned = runtime
            .scanned_plugin(plugin_id)
            .ok_or_else(|| CogxError::not_found("plugin is not installed"))?;
        let is_weblet = scanned.meta.weblet.is_some();
        let mut state =
            effective_solo_state(&runtime.root, plugin_id, &scanned.meta.solo, is_weblet);
        state.apply_appearance(&patch)?;
        apply_solo_policy(&mut state, is_weblet);
        save_solo_state(&runtime.root, plugin_id, &state)?;
        let running = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_plugin(workspace_id, plugin_id)
                .map(|(_, entry)| (entry.domain(), entry.plugin_mode()))
        };
        if let Some((Some(domain), Some(PluginMode::Solo))) = running {
            self.apply_solo_state_to_running_window(&domain, &state);
        }
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.appearance",
            "UPDATED",
            Some(
                format!(
                    "always_on_top={} click_through={} titlebar={} transparent={}",
                    state.always_on_top, state.click_through, state.titlebar, state.transparent
                )
                .as_str(),
            ),
        );
        Ok(state)
    }

    // 同步登记表外观字段并把状态实时应用到运行中的 Solo 窗口；不回调 Core 避免同线程重入。
    fn apply_solo_state_to_running_window(&self, domain: &str, state: &SoloWindowState) {
        let applied = self.update_solo_window(domain, |window| {
            window.always_on_top = state.always_on_top;
            window.click_through = state.click_through;
            window.titlebar = state.titlebar;
            window.transparent = state.transparent;
            window.clone()
        });
        if let Some(window) = applied {
            self.window_port.apply_solo_appearance(&window, state);
        }
    }

    /// 按当前形态重启插件：保留令牌并重新加载页面；原地重启保留原预设归属与承载窗口。
    pub fn restart_plugin(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        let options = WakeOptions {
            notify_failure: true,
            focus_when_running: true,
            preserve_presentation: true,
            ..WakeOptions::default()
        };
        self.restart_plugin_with_options(workspace_id, plugin_id, options)
    }

    /// 存储用量达到配额 85% 时请求弹出提示窗；同一插件同一配额只提示一次。
    pub fn maybe_warn_storage_quota(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        used: u64,
        quota: u64,
    ) {
        if quota == 0 || used == 0 || used.saturating_mul(100) < quota.saturating_mul(85) {
            return;
        }
        let key = format!("{}:{}:{quota}", workspace_id.as_str(), plugin_id.as_str());
        if !self.dialogs.should_warn_quota(key.as_str()) {
            return;
        }
        self.request_window(WindowRequest::OpenQuotaWarning {
            workspace_id: workspace_id.clone(),
            plugin_id: plugin_id.clone(),
            used_bytes: used,
            quota_bytes: quota,
        });
    }

    /// 在 Solo/Weblet 与 Dock 之间切换形态：保留令牌重启，失败不回滚并弹一次提示。
    pub fn switch_plugin_mode(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        mode: PluginMode,
    ) -> anyhow::Result<PluginView> {
        if mode == PluginMode::Wallpaper {
            return Err(CogxError::invalid_argument(
                "wallpaper mode must be started through a wallpaper display slot",
            )
            .into());
        }
        let entry = self.running_identity(workspace_id, plugin_id)?;
        let current_mode = entry.plugin_mode().unwrap_or(PluginMode::Dock);
        if current_mode == mode {
            let runtime = self.workspace_runtime(workspace_id)?;
            return self.build_plugin_view_for(&runtime, workspace_id, plugin_id);
        }
        let old_wallpaper_display = if current_mode == PluginMode::Wallpaper {
            entry.display_id().map(str::to_string)
        } else {
            None
        };
        let options = WakeOptions {
            force_mode: Some(mode),
            window_label_override: None,
            preset_id: None,
            notify_failure: true,
            focus_when_running: false,
            wallpaper_display_id: None,
            preserve_presentation: false,
        };
        let result = self.restart_plugin_with_options(workspace_id, plugin_id, options);
        match result {
            Ok(view) => {
                if let Some(display_id) = old_wallpaper_display {
                    let _ = self.with_wallpaper_slots(|store| store.clear_slot(&display_id));
                }
                if mode == PluginMode::Dock {
                    self.request_window(WindowRequest::OpenWorkspace {
                        workspace_id: workspace_id.clone(),
                        name: self.workspace_display_name(workspace_id),
                    });
                }
                self.logger.log_system(
                    "info",
                    Some(workspace_id),
                    Some(plugin_id),
                    "plugin.runtime.window.switch_mode",
                    "OK",
                    Some(mode_label(mode)),
                );
                Ok(view)
            }
            Err(error) => {
                self.logger.log_system(
                    "error",
                    Some(workspace_id),
                    Some(plugin_id),
                    "plugin.runtime.window.switch_mode",
                    "FAILED",
                    Some(error.to_string().as_str()),
                );
                self.notify_plugin_wake_failed(workspace_id, plugin_id, &error);
                Err(error)
            }
        }
    }

    /// 把 Solo/Weblet 窗口拉回主显示器中央并刷新落盘位置。
    pub fn center_plugin_window(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<RunningPluginView> {
        let entry = self.running_identity(workspace_id, plugin_id)?;
        if entry.plugin_mode() != Some(PluginMode::Solo) {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "window centering only applies to solo windows",
            )
            .into());
        }
        let domain = entry
            .domain()
            .ok_or_else(|| CogxError::internal("plugin instance is missing domain"))?;
        if !self.window_port.has_window_layer() {
            return Err(
                CogxError::new(ErrorCode::NotSupported, "window layer is unavailable").into(),
            );
        }
        let window = self
            .solo_window(&domain)
            .ok_or_else(|| CogxError::not_found("solo window is not open"))?;
        // 居中需要读取窗口几何与显示器，交给主线程窗口层执行，完成后由窗口层推送刷新。
        self.request_window(WindowRequest::CenterSolo { window });
        self.running_plugin_view(workspace_id, plugin_id)
    }

    /// 控制 Solo/Weblet 窗口的开发者工具开关；Dock 形态拒绝。
    pub fn set_plugin_window_devtools(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        open: bool,
    ) -> anyhow::Result<RunningPluginView> {
        let entry = self.running_identity(workspace_id, plugin_id)?;
        if entry.plugin_mode() != Some(PluginMode::Solo) {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "devtools switch only applies to solo windows",
            )
            .into());
        }
        let domain = entry
            .domain()
            .ok_or_else(|| CogxError::internal("plugin instance is missing domain"))?;
        if !self.window_port.has_window_layer() {
            return Err(
                CogxError::new(ErrorCode::NotSupported, "window layer is unavailable").into(),
            );
        }
        let window = self
            .solo_window(&domain)
            .ok_or_else(|| CogxError::not_found("solo window is not open"))?;
        self.window_port.set_solo_devtools(&window, open)?;
        self.update_solo_window(&domain, |entry| {
            entry.devtools_open = open;
        });
        self.running_plugin_view(workspace_id, plugin_id)
    }

    // 查找运行中实例的令牌条目；未运行时返回 NOT_FOUND。
    fn running_identity(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<TokenIdentity> {
        let found = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_plugin(workspace_id, plugin_id)
                .map(|(_, entry)| entry)
        };
        match found {
            Some(entry) => Ok(entry),
            None => Err(CogxError::not_found("plugin is not running").into()),
        }
    }

    // 拼装运行中实例视图：元数据取自运行期资源缓存或扫描结果，Solo 窗口状态优先取实时值。
    fn build_running_view(
        &self,
        runtime: &WorkspaceRuntime,
        entry: &TokenIdentity,
    ) -> anyhow::Result<RunningPluginView> {
        let plugin_id = entry
            .plugin_id()
            .ok_or_else(|| CogxError::internal("plugin instance is missing plugin id"))?;
        let domain = entry
            .domain()
            .ok_or_else(|| CogxError::internal("plugin instance is missing domain"))?;
        let meta = self.running_plugin_meta(runtime, &domain, &plugin_id)?;
        let mode = entry.plugin_mode().unwrap_or(PluginMode::Dock);
        let state = entry.state().unwrap_or(InstanceState::Loading);
        let mut solo_window: Option<SoloWindowState> = None;
        let mut devtools_open = false;
        if mode == PluginMode::Solo {
            let loaded =
                effective_solo_state(&runtime.root, &plugin_id, &meta.solo, meta.is_weblet);
            solo_window = Some(loaded);
            devtools_open = self
                .solo_window(&domain)
                .map(|item| item.devtools_open)
                .unwrap_or(false);
        }
        Ok(RunningPluginView {
            plugin_id,
            title: meta.title,
            mode,
            is_weblet: meta.is_weblet,
            state,
            started_at: entry.started_at(),
            launch_id: entry.launch_id().unwrap_or(0),
            preset_id: entry.preset_id().cloned(),
            solo_window,
            transparent_allowed: !meta.is_weblet,
            devtools_open,
            memory_bytes: self.plugin_memory_bytes(&domain),
            token_ready: true,
            api_ready: state == InstanceState::Ready,
            page_ready: entry.page_ready_recorded(),
        })
    }

    // 读取插件元数据：优先运行期资源缓存，其次磁盘扫描结果，最后按插件名兜底。
    fn running_plugin_meta(
        &self,
        runtime: &WorkspaceRuntime,
        domain: &str,
        plugin_id: &PluginId,
    ) -> anyhow::Result<RunningMeta> {
        let asset_meta = {
            let assets = self.plugin_resources.assets();
            assets.get(domain).map(|asset| asset.meta.clone())
        };
        if let Some(meta) = asset_meta {
            return Ok(RunningMeta {
                title: meta.title,
                is_weblet: meta.weblet.is_some(),
                solo: meta.solo,
            });
        }
        if let Some(scanned) = runtime.scanned_plugin(plugin_id) {
            return Ok(RunningMeta {
                title: scanned.meta.title.clone(),
                is_weblet: scanned.meta.weblet.is_some(),
                solo: scanned.meta.solo.clone(),
            });
        }
        let plugin_name = plugin_id.plugin_name()?;
        Ok(RunningMeta {
            title: plugin_name.as_str().to_string(),
            is_weblet: false,
            solo: SoloMeta::default(),
        })
    }
}

// 读取并归一化 Solo 窗口生效状态：加载落盘状态或回退 meta 预设，并统一执行 Weblet 策略。
fn effective_solo_state(
    root: &Path,
    plugin_id: &PluginId,
    solo_meta: &SoloMeta,
    is_weblet: bool,
) -> SoloWindowState {
    let mut state = load_solo_state(root, plugin_id)
        .unwrap_or_else(|| SoloWindowState::initial(solo_meta, &[]));
    state.sanitize();
    apply_solo_policy(&mut state, is_weblet);
    state
}

// 统一 Solo 外观策略：一般 Solo 插件可透明；Weblet 强制不透明、系统标题栏且不穿透。
fn apply_solo_policy(state: &mut SoloWindowState, is_weblet: bool) {
    if is_weblet {
        state.click_through = false;
        state.titlebar = true;
        state.transparent = false;
    }
}

// 形态切换日志里的目标形态文本。
fn mode_label(mode: PluginMode) -> &'static str {
    match mode {
        PluginMode::Dock => "DOCK",
        PluginMode::Solo => "SOLO",
        PluginMode::Wallpaper => "WALLPAPER",
    }
}
