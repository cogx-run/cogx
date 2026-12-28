//! 运行中的插件：实例视图、Solo/Weblet 外观更新、形态切换、出界居中与开发者工具开关。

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

    /// 局部更新 Solo/Weblet 窗口外观：校验后写盘并实时应用到窗口。
    pub fn set_plugin_window_appearance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        patch: SoloAppearancePatch,
    ) -> anyhow::Result<RunningPluginView> {
        let entry = self.running_identity(workspace_id, plugin_id)?;
        if entry.plugin_mode() != Some(PluginMode::Solo) {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "window appearance only applies to solo windows",
            )
            .into());
        }
        let runtime = self.workspace_runtime(workspace_id)?;
        let domain = entry
            .domain()
            .ok_or_else(|| CogxError::internal("plugin instance is missing domain"))?;
        let meta = self.running_plugin_meta(&runtime, &domain, plugin_id)?;
        let mut state = match load_solo_state(&runtime.root, plugin_id) {
            Some(value) => value,
            None => SoloWindowState::initial(&meta.solo, &[]),
        };
        state.sanitize();
        state.apply_appearance(&patch)?;
        // 任意 Solo 插件（含 Weblet）都可透明；Weblet 必须保留系统标题栏且不参与鼠标穿透。
        if meta.is_weblet {
            state.click_through = false;
            state.titlebar = true;
        }
        save_solo_state(&runtime.root, plugin_id, &state)?;
        // 先同步登记表里的外观标记，再把最新状态应用到窗口；两步都不回调 Core，避免同线程重入。
        let applied = self.update_solo_window(&domain, |window| {
            window.always_on_top = state.always_on_top;
            window.click_through = state.click_through;
            window.titlebar = state.titlebar;
            window.transparent = state.transparent;
            window.clone()
        });
        if let Some(window) = applied {
            self.window_port.apply_solo_appearance(&window, &state);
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
        // 返回最新实例视图即可，调用方本地更新；避免每次勾选触发所有窗口全量刷新。
        self.build_running_view(&runtime, &entry)
    }

    /// 读取插件 Solo 窗口外观与几何状态；未运行或未保存时按 meta 预设兜底。
    pub fn plugin_solo_appearance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<SoloWindowState> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let scanned = match runtime.scanned_plugin(plugin_id) {
            Some(value) => value,
            None => return Err(CogxError::not_found("plugin is not installed").into()),
        };
        let is_weblet = scanned.meta.weblet.is_some();
        let mut state = load_solo_state(&runtime.root, plugin_id)
            .unwrap_or_else(|| SoloWindowState::initial(&scanned.meta.solo, &[]));
        state.sanitize();
        if is_weblet {
            state.titlebar = true;
            state.click_through = false;
        }
        Ok(state)
    }

    /// 更新插件 Solo 窗口外观（运行与否均可）：写盘并在运行中时实时应用。
    pub fn set_plugin_solo_appearance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        patch: SoloAppearancePatch,
    ) -> anyhow::Result<SoloWindowState> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let scanned = match runtime.scanned_plugin(plugin_id) {
            Some(value) => value,
            None => return Err(CogxError::not_found("plugin is not installed").into()),
        };
        let is_weblet = scanned.meta.weblet.is_some();
        let mut state = load_solo_state(&runtime.root, plugin_id)
            .unwrap_or_else(|| SoloWindowState::initial(&scanned.meta.solo, &[]));
        state.sanitize();
        state.apply_appearance(&patch)?;
        if is_weblet {
            state.click_through = false;
            state.titlebar = true;
        }
        save_solo_state(&runtime.root, plugin_id, &state)?;
        let running = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_plugin(workspace_id, plugin_id)
                .map(|(_, entry)| (entry.domain(), entry.plugin_mode()))
        };
        if let Some((Some(domain), Some(PluginMode::Solo))) = running
            && let Some(window) = self.update_solo_window(&domain, |window| {
                window.always_on_top = state.always_on_top;
                window.click_through = state.click_through;
                window.titlebar = state.titlebar;
                window.transparent = state.transparent;
                window.clone()
            })
        {
            self.window_port.apply_solo_appearance(&window, &state);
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

    /// 按当前形态重启插件：保留令牌并重新加载页面。
    pub fn restart_plugin(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        let options = WakeOptions {
            notify_failure: true,
            focus_when_running: true,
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
        let entry = self.running_identity(workspace_id, plugin_id)?;
        let current_mode = entry.plugin_mode().unwrap_or(PluginMode::Dock);
        if current_mode == mode {
            let runtime = self.workspace_runtime(workspace_id)?;
            return self.build_plugin_view_for(&runtime, workspace_id, plugin_id);
        }
        let options = WakeOptions {
            force_mode: Some(mode),
            window_label_override: None,
            preset_id: None,
            notify_failure: true,
            focus_when_running: false,
        };
        let result = self.restart_plugin_with_options(workspace_id, plugin_id, options);
        match result {
            Ok(view) => {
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
            let mut loaded = load_solo_state(&runtime.root, &plugin_id)
                .unwrap_or_else(|| SoloWindowState::initial(&meta.solo, &[]));
            loaded.sanitize();
            if meta.is_weblet {
                loaded.click_through = false;
                loaded.titlebar = true;
            }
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
            preset_id: entry.preset_id().cloned(),
            solo_window,
            transparent_allowed: true,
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

// 形态切换日志里的目标形态文本。
fn mode_label(mode: PluginMode) -> &'static str {
    match mode {
        PluginMode::Dock => "DOCK",
        PluginMode::Solo => "SOLO",
    }
}
