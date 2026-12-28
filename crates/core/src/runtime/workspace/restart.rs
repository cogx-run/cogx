//! 保留令牌的插件重启：关闭旧展示面、从磁盘重载数据、原地更新令牌表参数后重新唤起。

use crate::CogxError;
use crate::contract::InstanceState;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginView;
use crate::contract::WorkspaceId;
use crate::identity::WindowKind;
use crate::plugin_domain;
use crate::time::now_unix_ms;

use super::lifecycle::spawn_ready_timeout;
use super::plugins::WakeOptions;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use crate::runtime::state::PluginAsset;
use crate::runtime::window_request::WindowRequest;

impl CoreRuntime {
    /// 在指定位置重启插件：保留原令牌，从磁盘重新加载数据并更新令牌表后重新启动。
    pub fn restart_plugin_with_options(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        options: WakeOptions,
    ) -> anyhow::Result<PluginView> {
        let existing = {
            let tokens = lock_recover(&self.tokens);
            tokens.find_plugin(workspace_id, plugin_id)
        };
        let Some((token, old_entry)) = existing else {
            return self.open_plugin_internal(workspace_id, plugin_id, options);
        };
        let runtime = self.workspace_runtime(workspace_id)?;
        runtime.rescan()?;
        let Some(scanned) = runtime.scanned_plugin(plugin_id) else {
            return Err(CogxError::not_found("plugin is not installed").into());
        };
        let source = plugin_id.source()?;
        let is_weblet = scanned.meta.weblet.is_some();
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
            None => old_entry.plugin_mode().unwrap_or(scanned.meta.default_mode),
        };
        let wallpaper_display_id = match mode {
            PluginMode::Wallpaper => options
                .wallpaper_display_id
                .clone()
                .or_else(|| old_entry.display_id().map(str::to_string))
                .ok_or_else(|| {
                    CogxError::invalid_argument("wallpaper display is required for wallpaper mode")
                })?,
            _ => String::new(),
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
                crate::address::wallpaper_window_label(wallpaper_display_id.as_str())
            }
        };
        let domain = plugin_domain(&scanned.plugin_name, &source, workspace_id);
        // 从磁盘重新加载授权、配额与占用统计，再更新令牌表参数。
        let auth = runtime.permissions.read_record(plugin_id);
        runtime.storage.initialize_usage(plugin_id)?;
        runtime
            .storage
            .set_quota(plugin_id, crate::quota_mb_to_bytes(auth.quota_mb));
        let old_mode = old_entry.plugin_mode();
        let old_label = old_entry.window_label().map(str::to_string);
        let old_solo_label = old_entry.solo_window().map(|window| window.label.clone());
        self.reset_instance_keeping_token(workspace_id, plugin_id);
        let started_at = now_unix_ms();
        let launch_id = self.next_launch_id();
        let config = crate::effective_config(&runtime.root, plugin_id, &scanned.meta.config);
        {
            let mut tokens = lock_recover(&self.tokens);
            tokens.update_entry(&token, |entry| {
                if let Some(plugin) = entry.as_plugin_mut() {
                    plugin.plugin_mode = mode;
                    plugin.window_kind = match mode {
                        PluginMode::Dock => WindowKind::DockPlugin,
                        PluginMode::Solo => WindowKind::Solo,
                        PluginMode::Wallpaper => WindowKind::Wallpaper,
                    };
                    plugin.window_label = window_label.clone();
                    plugin.preset_id = options.preset_id.clone();
                    plugin.state = InstanceState::Loading;
                    plugin.started_at = started_at;
                    plugin.page_connections.clear();
                    plugin.page_ready_recorded = false;
                    plugin.auth = auth;
                    plugin.config = Some(config);
                    plugin.display_id = if mode == PluginMode::Wallpaper {
                        Some(wallpaper_display_id.clone())
                    } else {
                        None
                    };
                    plugin.launch_id = launch_id;
                }
            });
        }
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
        self.logger.log_startup(
            "info",
            workspace_id,
            plugin_id,
            "token_ready",
            0,
            None,
            started_at,
        );
        if self.ready_timeout_secs > 0 {
            spawn_ready_timeout(
                self,
                domain.clone(),
                token.clone(),
                launch_id,
                self.ready_timeout_secs,
            );
        }
        self.spawn_memory_baseline(&domain);
        // 关闭旧 Solo 窗口（目标窗口标签变化时）；Dock 旧展示面由前端刷新移除。
        if old_mode == Some(PluginMode::Solo)
            && old_label.as_deref() != Some(window_label.as_str())
            && let Some(old_window_label) = old_solo_label.or(old_label.clone())
        {
            self.request_window(WindowRequest::CloseSolo {
                domain: domain.clone(),
                window_label: old_window_label,
            });
        }
        // 离开壁纸模式或更换显示器时关闭旧壁纸窗口。
        if old_mode == Some(PluginMode::Wallpaper)
            && old_label.as_deref() != Some(window_label.as_str())
            && let Some(old_window_label) = old_label
        {
            self.request_window(WindowRequest::CloseWallpaper {
                window_label: old_window_label,
            });
        }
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
                launch_id,
            });
        }
        if mode == PluginMode::Wallpaper {
            self.request_window(WindowRequest::OpenWallpaper {
                workspace_id: workspace_id.clone(),
                display_id: wallpaper_display_id,
                title: scanned.meta.title.clone(),
                target: crate::runtime::window_request::WallpaperWindowTarget::Plugin {
                    plugin_id: plugin_id.clone(),
                    domain: domain.clone(),
                    launch_id,
                },
            });
        }
        let view = self.build_plugin_view_for(&runtime, workspace_id, plugin_id)?;
        self.notify_plugins_changed(workspace_id);
        self.notify_presets_changed(workspace_id);
        Ok(view)
    }
}
