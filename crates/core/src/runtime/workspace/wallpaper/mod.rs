//! 壁纸镜像：工作区显示器配置、独立镜像实例启停、跨工作区归属与启动恢复。
//!
//! 每个显示器全局只允许一条配置和一个运行窗口；插件与壁纸镜像共存时由分发层拦截壁纸写入。

mod displays;
mod lifecycle;

use std::path::PathBuf;

use crate::CogxError;
use crate::address;
use crate::contract::DEFAULT_WALLPAPER_SCALE_PERCENT;
use crate::contract::HOST_EVENT_WORKSPACES_CHANGED;
use crate::contract::PluginId;
use crate::contract::WallpaperDisplayConfig;
use crate::contract::WorkspaceId;
use crate::identity::TokenIdentity;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use crate::runtime::state::PluginAsset;
use crate::runtime::window_request::WindowRequest;
use crate::time::now_unix_ms;
use crate::wallpaper_domain;
use crate::workspace::read_workspace_meta;
use crate::workspace::write_workspace_meta;
use displays::is_valid_scale;
use displays::validate_wallpaper_scale;
use serde_json::json;

impl CoreRuntime {
    /// 保存工作区在某显示器的壁纸镜像配置：插件与缩放比例按需更新，自动清空其他工作区同显示器配置。
    ///
    /// 正在运行的旧壁纸会被替换或停止；同一插件运行中仅调整缩放时只热更新缩放，不重建实例。
    pub fn set_wallpaper_config(
        &self,
        workspace_id: &WorkspaceId,
        display_id: &str,
        plugin_id: Option<&str>,
        scale_percent: Option<u32>,
    ) -> anyhow::Result<()> {
        if !address::is_valid_display_id(display_id) {
            return Err(
                CogxError::invalid_argument(format!("invalid display id: {display_id}")).into(),
            );
        }
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)?
        };
        let root = PathBuf::from(&record.path);
        let mut meta = read_workspace_meta(&root);
        let existing = meta
            .preferences
            .wallpapers
            .iter()
            .find(|item| item.display_id == display_id)
            .cloned();
        let next_plugin = match plugin_id {
            Some(value) => value.trim().to_string(),
            None => existing
                .as_ref()
                .map(|item| item.plugin_id.clone())
                .unwrap_or_default(),
        };
        let next_scale = match scale_percent {
            Some(value) => {
                validate_wallpaper_scale(value)?;
                value
            }
            None => existing
                .as_ref()
                .map(|item| item.scale_percent)
                .filter(|value| is_valid_scale(*value))
                .unwrap_or(DEFAULT_WALLPAPER_SCALE_PERCENT),
        };
        if !next_plugin.is_empty() {
            let parsed = PluginId::parse(&next_plugin).map_err(|error| {
                CogxError::invalid_argument(format!("invalid wallpaper plugin id: {error}"))
            })?;
            self.validate_wallpaper_plugin(workspace_id, &parsed)?;
        }
        let old_plugin = existing
            .as_ref()
            .map(|item| item.plugin_id.clone())
            .unwrap_or_default();
        let was_running = existing.as_ref().map(|item| item.running).unwrap_or(false);
        let scale_changed = existing
            .as_ref()
            .map(|item| item.scale_percent != next_scale)
            .unwrap_or(true);
        let running = self.running_wallpaper_on_display(display_id);
        let same_runner = running
            .as_ref()
            .map(|(run_workspace, run_plugin)| {
                run_workspace == workspace_id
                    && !next_plugin.is_empty()
                    && run_plugin.as_str() == next_plugin
            })
            .unwrap_or(false);
        let mut restart = false;
        if running.is_some() && !same_runner {
            let runner_workspace = running.as_ref().map(|item| item.0.clone());
            // 原工作区正在运行的壁纸换了插件时保持运行：终止旧令牌但不关闭窗口，交给窗口层复用导航。
            let will_restart = was_running
                && !next_plugin.is_empty()
                && runner_workspace.as_ref() == Some(workspace_id);
            self.stop_wallpaper_instance(display_id, !will_restart, "REPLACED");
            if will_restart {
                restart = true;
            }
        }
        let running_same_plugin = same_runner && old_plugin == next_plugin;
        let new_running = if next_plugin.is_empty() {
            false
        } else if running_same_plugin {
            true
        } else {
            restart
        };
        self.clear_other_wallpaper_owners(workspace_id, display_id);
        meta.preferences
            .wallpapers
            .retain(|item| item.display_id != display_id);
        if !next_plugin.is_empty() {
            meta.preferences.wallpapers.push(WallpaperDisplayConfig {
                display_id: display_id.to_string(),
                plugin_id: next_plugin.clone(),
                scale_percent: next_scale,
                running: new_running,
            });
        }
        write_workspace_meta(&root, &meta)?;
        if running_same_plugin && scale_changed {
            self.request_window(WindowRequest::ApplyWallpaperScale {
                window_label: address::wallpaper_window_label(display_id),
                scale_percent: next_scale,
            });
        }
        if restart {
            self.start_wallpaper(workspace_id, display_id)?;
        }
        self.broadcast_host_event(
            HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(())
    }

    /// 启动指定显示器的壁纸镜像：不要求插件已打开或工作区主窗已打开，按工作区配置自动加载运行时。
    pub fn start_wallpaper(
        &self,
        workspace_id: &WorkspaceId,
        display_id: &str,
    ) -> anyhow::Result<()> {
        if !address::is_valid_display_id(display_id) {
            return Err(
                CogxError::invalid_argument(format!("invalid display id: {display_id}")).into(),
            );
        }
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)?
        };
        let root = PathBuf::from(&record.path);
        let meta = read_workspace_meta(&root);
        let config = meta
            .preferences
            .wallpapers
            .iter()
            .find(|item| item.display_id == display_id)
            .cloned()
            .ok_or_else(|| CogxError::not_found("wallpaper config not found for display"))?;
        let plugin_text = config.plugin_id.trim().to_string();
        if plugin_text.is_empty() {
            return Err(CogxError::invalid_argument("wallpaper plugin is not selected").into());
        }
        let plugin_id = PluginId::parse(&plugin_text).map_err(|error| {
            CogxError::invalid_argument(format!("invalid wallpaper plugin id: {error}"))
        })?;
        let scanned = self.validate_wallpaper_plugin(workspace_id, &plugin_id)?;
        // 先结束该显示器上的旧镜像实例；窗口层会复用同一壁纸窗口并导航到新地址。
        self.stop_wallpaper_instance(display_id, false, "REPLACED");
        let runtime = if self.has_workspace_runtime(workspace_id) {
            self.workspace_runtime(workspace_id)?
        } else {
            self.ensure_workspace_runtime_loaded(workspace_id)?
        };
        let source = plugin_id.source()?;
        let domain = wallpaper_domain(&scanned.plugin_name, &source, workspace_id, display_id);
        let window_label = address::wallpaper_window_label(display_id);
        let auth = runtime.permissions.read_record(&plugin_id);
        runtime.storage.initialize_usage(&plugin_id)?;
        runtime
            .storage
            .set_quota(&plugin_id, crate::quota_mb_to_bytes(auth.quota_mb));
        let config_values =
            crate::effective_config(&runtime.root, &plugin_id, &scanned.meta.config);
        let started_at = now_unix_ms();
        let identity = TokenIdentity::wallpaper(
            workspace_id.clone(),
            source,
            scanned.plugin_name.clone(),
            display_id.to_string(),
            window_label,
            started_at,
            auth,
        );
        let token = {
            let mut tokens = lock_recover(&self.tokens);
            tokens.issue(identity)?
        };
        {
            let mut tokens = lock_recover(&self.tokens);
            tokens.update_entry(&token, |entry| {
                if let Some(plugin) = entry.as_plugin_mut() {
                    plugin.config = Some(config_values);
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
        self.set_workspace_wallpaper_running(workspace_id, display_id, true);
        let title = scanned.meta.title.clone();
        self.request_window(WindowRequest::OpenWallpaper {
            workspace_id: workspace_id.clone(),
            plugin_id: plugin_id.clone(),
            domain: domain.clone(),
            display_id: display_id.to_string(),
            title,
            scale_percent: config.scale_percent,
        });
        self.logger.log_system(
            "info",
            Some(workspace_id),
            Some(&plugin_id),
            "wallpaper.lifecycle",
            "OPENED",
            Some(
                format!(
                    "display={display_id} scale={} domain={domain}",
                    config.scale_percent
                )
                .as_str(),
            ),
        );
        self.broadcast_host_event(
            HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(())
    }

    /// 停止指定显示器的壁纸镜像并同步清理运行标记。
    pub fn stop_wallpaper(&self, display_id: &str) -> anyhow::Result<()> {
        if !address::is_valid_display_id(display_id) {
            return Err(
                CogxError::invalid_argument(format!("invalid display id: {display_id}")).into(),
            );
        }
        let stopped = self.stop_wallpaper_instance(display_id, true, "STOPPED");
        if !stopped {
            self.clear_display_running_flags(display_id);
        }
        self.broadcast_host_event(HOST_EVENT_WORKSPACES_CHANGED, json!({}));
        Ok(())
    }
}
