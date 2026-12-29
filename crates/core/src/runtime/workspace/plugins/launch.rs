//! 插件启动公共步骤：可运行性校验、形态与承载推导、展示窗口派发与启动看护。
//!
//! 打开、重启、模式切换、故障重启、预设槽位与壁纸恢复共用这里的规则，
//! 避免各入口各自复制校验与窗口请求逻辑。

use crate::CogxError;
use crate::contract::ErrorCode;
use crate::contract::PluginEntry;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PresetId;
use crate::contract::WorkspaceId;
use crate::identity::Token;
use crate::lock_recover;
use crate::plugin::ScannedPlugin;
use crate::plugin_domain;
use crate::runtime::state::CoreRuntime;
use crate::runtime::state::PluginAsset;
use crate::runtime::window_request::WallpaperWindowTarget;
use crate::runtime::window_request::WindowRequest;
use crate::runtime::workspace::WorkspaceRuntime;

use super::super::lifecycle::spawn_ready_timeout;

/// 可启动插件：预检后的扫描结果、登记项与派生身份。
pub(crate) struct RunnablePlugin {
    pub scanned: ScannedPlugin,
    pub entry: Option<PluginEntry>,
    pub is_weblet: bool,
    pub domain: String,
}

impl CoreRuntime {
    /// 重扫工作区并校验插件可启动，返回统一启动信息。
    pub(crate) fn inspect_runnable_plugin(
        &self,
        runtime: &WorkspaceRuntime,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<RunnablePlugin> {
        runtime.rescan()?;
        let scanned = match runtime.scanned_plugin(plugin_id) {
            Some(value) => value,
            None => return Err(CogxError::not_found("plugin is not installed").into()),
        };
        let entry = runtime.entry(plugin_id);
        let source = plugin_id.source()?;
        let is_built_in = source.is_built_in();
        let (added, enabled) = match &entry {
            Some(item) => (item.added || is_built_in, item.enabled),
            None => (is_built_in, is_built_in),
        };
        if !added {
            return Err(CogxError::new(ErrorCode::NotSupported, "plugin is not added").into());
        }
        if !enabled {
            return Err(CogxError::new(ErrorCode::NotSupported, "plugin is disabled").into());
        }
        let is_weblet = scanned.meta.weblet.is_some();
        let domain = plugin_domain(&scanned.plugin_name, &source, workspace_id);
        Ok(RunnablePlugin {
            scanned,
            entry,
            is_weblet,
            domain,
        })
    }

    /// 解析最终运行形态：Weblet 固定 Solo，显式形态需要满足平台限制。
    pub(crate) fn resolve_plugin_mode(
        &self,
        force_mode: Option<PluginMode>,
        entry_default: Option<PluginMode>,
        meta_default: PluginMode,
        old_mode: Option<PluginMode>,
        is_weblet: bool,
    ) -> anyhow::Result<PluginMode> {
        match force_mode {
            Some(PluginMode::Dock) if is_weblet => {
                Err(CogxError::invalid_argument("weblet plugin can only run as solo").into())
            }
            Some(PluginMode::Wallpaper) if is_weblet => Err(CogxError::invalid_argument(
                "weblet plugin cannot run in wallpaper mode",
            )
            .into()),
            Some(force) => Ok(force),
            None if is_weblet => Ok(PluginMode::Solo),
            None => Ok(old_mode.or(entry_default).unwrap_or(meta_default)),
        }
    }

    /// 解析壁纸显示器标识：本次显式指定优先，否则沿用原实例显示器。
    pub(crate) fn resolve_wallpaper_display(
        requested: Option<&str>,
        previous: Option<&str>,
    ) -> anyhow::Result<String> {
        match requested.or(previous) {
            Some(display_id) => Ok(display_id.to_string()),
            None => Err(CogxError::invalid_argument(
                "wallpaper display is required for wallpaper mode",
            )
            .into()),
        }
    }

    /// 推导插件承载窗口标签。
    pub(crate) fn resolve_plugin_window_label(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        mode: PluginMode,
        is_weblet: bool,
        window_label_override: Option<&str>,
        display_id: Option<&str>,
    ) -> anyhow::Result<String> {
        match mode {
            PluginMode::Solo => Ok(if is_weblet {
                crate::address::weblet_window_label(workspace_id, plugin_id)
            } else {
                crate::address::solo_window_label(workspace_id, plugin_id)
            }),
            PluginMode::Dock => Ok(match window_label_override {
                Some(label) => label.to_string(),
                None => crate::address::workspace_label(workspace_id),
            }),
            PluginMode::Wallpaper => {
                let Some(display_id) = display_id else {
                    return Err(CogxError::invalid_argument(
                        "wallpaper display is required for wallpaper mode",
                    )
                    .into());
                };
                Ok(crate::address::wallpaper_window_label(display_id))
            }
        }
    }

    /// 写入运行期插件资源快照，并统一挂接 `token_ready` 日志、启动超时看护与内存基线。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn finish_instance_launch(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        domain: &str,
        scanned: &ScannedPlugin,
        token: &Token,
        launch_id: u64,
        started_at: i64,
    ) {
        {
            let mut assets = self.plugin_resources.assets_mut();
            assets.insert(
                domain.to_string(),
                PluginAsset {
                    directory: scanned.directory.clone(),
                    meta: scanned.meta.clone(),
                },
            );
        }
        self.logger.log_startup(
            "info",
            workspace_id,
            plugin_id,
            "token_ready",
            crate::time::elapsed_ms_since(started_at),
            None,
            started_at,
        );
        if self.ready_timeout_secs > 0 {
            spawn_ready_timeout(
                self,
                domain.to_string(),
                token.clone(),
                launch_id,
                self.ready_timeout_secs,
            );
        }
        self.spawn_memory_baseline(domain);
    }

    /// 按形态派发展示窗口：Solo 打开独立窗，Wallpaper 打开/复用壁纸窗；Dock 由主窗承载。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn request_plugin_presentation(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        runtime: &WorkspaceRuntime,
        scanned: &ScannedPlugin,
        mode: PluginMode,
        domain: &str,
        display_id: Option<&str>,
        launch_id: u64,
    ) {
        match mode {
            PluginMode::Solo => {
                self.request_window(WindowRequest::OpenSolo {
                    workspace_id: workspace_id.clone(),
                    plugin_id: plugin_id.clone(),
                    plugin_name: scanned.plugin_name.clone(),
                    domain: domain.to_string(),
                    title: scanned.meta.title.clone(),
                    workspace_root: runtime.root.clone(),
                    solo: scanned.meta.solo.clone(),
                    weblet: scanned.meta.weblet.clone(),
                    launch_id,
                });
            }
            PluginMode::Wallpaper => {
                self.request_window(WindowRequest::OpenWallpaper {
                    workspace_id: workspace_id.clone(),
                    display_id: display_id.unwrap_or_default().to_string(),
                    title: scanned.meta.title.clone(),
                    target: WallpaperWindowTarget::Plugin {
                        plugin_id: plugin_id.clone(),
                        domain: domain.to_string(),
                        launch_id,
                    },
                });
            }
            PluginMode::Dock => {}
        }
    }

    /// 按目标位置打开展示面：Dock 普通插件补工作区标签，预设槽位交给前端视口，Solo 与壁纸请求独立窗口。
    ///
    /// 每次启动或重启都会分配新的 `launch_id`，前端据此重建 iframe，确保新页面重新完成 ready 握手。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn present_plugin_instance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        runtime: &WorkspaceRuntime,
        scanned: &ScannedPlugin,
        mode: PluginMode,
        preset_id: Option<&PresetId>,
        domain: &str,
        display_id: Option<&str>,
        launch_id: u64,
        activate_tab: bool,
    ) {
        if mode == PluginMode::Dock {
            if preset_id.is_none() {
                self.ensure_plugin_tab(workspace_id, plugin_id, &scanned.meta.title, activate_tab);
            }
            return;
        }
        self.request_plugin_presentation(
            workspace_id,
            plugin_id,
            runtime,
            scanned,
            mode,
            domain,
            display_id,
            launch_id,
        );
    }

    /// 关闭旧展示面：独立窗口按形态或标签变化关闭，非普通 Dock 标签的目标位置移除旧插件标签页。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn dismiss_plugin_presentation(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        domain: &str,
        old_mode: Option<PluginMode>,
        old_label: Option<&str>,
        old_solo_label: Option<&str>,
        target_mode: PluginMode,
        target_label: &str,
        target_preset: Option<&PresetId>,
    ) {
        if old_mode == Some(PluginMode::Solo)
            && (target_mode != PluginMode::Solo || old_label != Some(target_label))
            && let Some(label) = old_solo_label.or(old_label)
        {
            self.request_window(WindowRequest::CloseSolo {
                domain: domain.to_string(),
                window_label: label.to_string(),
            });
        }
        if old_mode == Some(PluginMode::Wallpaper)
            && (target_mode != PluginMode::Wallpaper || old_label != Some(target_label))
            && let Some(label) = old_label
        {
            self.request_window(WindowRequest::CloseWallpaper {
                window_label: label.to_string(),
            });
        }
        // 目标不是普通 Dock 标签（Solo、壁纸或预设槽位）时移除旧的工作区插件标签，避免同一插件多处同时展示。
        if target_mode != PluginMode::Dock || target_preset.is_some() {
            self.remove_plugin_tab(workspace_id, plugin_id);
        }
    }

    /// 写入新登记实例的预设归属与壁纸显示器标识。
    pub(crate) fn apply_instance_scope(
        &self,
        token: &Token,
        preset_id: Option<&PresetId>,
        display_id: Option<&str>,
    ) {
        if preset_id.is_none() && display_id.is_none() {
            return;
        }
        let mut tokens = lock_recover(&self.tokens);
        tokens.update_entry(token, |entry| {
            if let Some(plugin) = entry.as_plugin_mut() {
                if let Some(preset_id) = preset_id {
                    plugin.preset_id = Some(preset_id.clone());
                }
                if let Some(display_id) = display_id {
                    plugin.display_id = Some(display_id.to_string());
                }
            }
        });
    }
}
