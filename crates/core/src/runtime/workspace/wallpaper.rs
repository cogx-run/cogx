//! 壁纸镜像：工作区显示器配置、独立镜像实例启停、跨工作区归属与启动恢复。
//!
//! 每个显示器全局只允许一条配置和一个运行窗口；插件与壁纸镜像共存时由分发层拦截壁纸写入。

use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;

use crate::CogxError;
use crate::address;
use crate::contract::DEFAULT_WALLPAPER_SCALE_PERCENT;
use crate::contract::ErrorCode;
use crate::contract::HOST_EVENT_WORKSPACES_CHANGED;
use crate::contract::MAX_WALLPAPER_SCALE_PERCENT;
use crate::contract::MIN_WALLPAPER_SCALE_PERCENT;
use crate::contract::PluginId;
use crate::contract::WallpaperDisplayConfig;
use crate::contract::WallpaperDisplayView;
use crate::contract::WallpaperMonitor;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::identity::TokenIdentity;
use crate::lock_recover;
use crate::plugin::ScannedPlugin;
use crate::runtime::state::CoreRuntime;
use crate::runtime::state::PluginAsset;
use crate::runtime::window_request::WindowRequest;
use crate::time::now_unix_ms;
use crate::wallpaper_domain;
use crate::workspace::read_workspace_meta;
use crate::workspace::write_workspace_meta;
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
            .map(|(run_workspace, run_plugin, ..)| {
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
        let stale = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_wallpaper_by_display(display_id)
                .map(|(_, entry)| entry)
        };
        if let Some(stale) = stale {
            let stale_workspace = stale.workspace_id().cloned();
            let stale_display = stale
                .wallpaper_display_id()
                .unwrap_or(display_id)
                .to_string();
            if let Some(old_domain) = stale.domain()
                && let Some(removed) = self.terminate_instance(&old_domain, None, false, |_| {})
                && let Some(old_workspace) = removed.workspace_id().cloned()
                && &old_workspace != workspace_id
            {
                self.set_workspace_wallpaper_running(&old_workspace, &stale_display, false);
            }
            if let Some(old_workspace) = stale_workspace
                && &old_workspace != workspace_id
            {
                self.set_workspace_wallpaper_running(&old_workspace, &stale_display, false);
            }
        }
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
            window_label.clone(),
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
            window_label,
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
        let removed = self.stop_wallpaper_instance(display_id, true, "STOPPED");
        if removed.is_none() {
            self.clear_display_running_flags(display_id);
        }
        self.broadcast_host_event(HOST_EVENT_WORKSPACES_CHANGED, json!({}));
        Ok(())
    }

    /// 应用启动时恢复配置为运行中的壁纸镜像；显示器已不存在或插件不可用时只关闭运行标记并记日志。
    pub fn restore_wallpapers(&self, available_display_ids: &[String]) {
        let records: Vec<WorkspaceRecord> = {
            let registry = self.workspace.registry();
            registry.records().to_vec()
        };
        let mut starts: Vec<(WorkspaceId, String)> = Vec::new();
        for record in &records {
            let root = PathBuf::from(&record.path);
            let mut meta = read_workspace_meta(&root);
            let mut changed = false;
            for config in &mut meta.preferences.wallpapers {
                if !config.running {
                    continue;
                }
                let plugin_text = config.plugin_id.trim().to_string();
                if plugin_text.is_empty() || !available_display_ids.contains(&config.display_id) {
                    config.running = false;
                    changed = true;
                    continue;
                }
                starts.push((record.workspace_id.clone(), config.display_id.clone()));
            }
            if changed && let Err(error) = write_workspace_meta(&root, &meta) {
                self.logger.log_system(
                    "warn",
                    Some(&record.workspace_id),
                    None,
                    "wallpaper.lifecycle",
                    "RESTORE_META_FAILED",
                    Some(error.to_string().as_str()),
                );
            }
        }
        let mut started_displays: Vec<String> = Vec::new();
        for (workspace_id, display_id) in starts {
            if started_displays.contains(&display_id) {
                continue;
            }
            started_displays.push(display_id.clone());
            if let Err(error) = self.start_wallpaper(&workspace_id, &display_id) {
                self.set_workspace_wallpaper_running(&workspace_id, &display_id, false);
                self.logger.log_system(
                    "warn",
                    Some(&workspace_id),
                    None,
                    "wallpaper.lifecycle",
                    "RESTORE_FAILED",
                    Some(format!("display={display_id} {error}").as_str()),
                );
            }
        }
    }

    /// 壁纸窗口销毁后兜底终止对应镜像实例并关闭运行标记。
    pub fn handle_wallpaper_window_closed(&self, display_id: &str, window_label: &str) {
        let target = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_wallpaper_by_display(display_id)
                .filter(|(_, entry)| entry.window_label() == Some(window_label))
                .map(|(_, entry)| entry)
        };
        let Some(entry) = target else {
            return;
        };
        let Some(domain) = entry.domain() else {
            return;
        };
        let workspace_id = entry.workspace_id().cloned();
        if self
            .terminate_instance(&domain, None, false, |_| {})
            .is_some()
            && let Some(workspace_id) = workspace_id
        {
            self.set_workspace_wallpaper_running(&workspace_id, display_id, false);
            self.broadcast_host_event(
                HOST_EVENT_WORKSPACES_CHANGED,
                json!({ "workspace_id": workspace_id.as_str() }),
            );
        }
    }

    /// 停止指定工作区的全部壁纸镜像（工作区注销、移动、重定位时调用）。
    pub fn stop_workspace_wallpapers(&self, workspace_id: &WorkspaceId) {
        let targets = {
            let tokens = lock_recover(&self.tokens);
            tokens.wallpaper_instances()
        };
        for entry in targets {
            if entry.workspace_id() != Some(workspace_id) {
                continue;
            }
            self.terminate_wallpaper_entry(&entry);
        }
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)
        };
        if let Ok(record) = record {
            let root = PathBuf::from(&record.path);
            let mut meta = read_workspace_meta(&root);
            let mut changed = false;
            for config in &mut meta.preferences.wallpapers {
                if config.running {
                    config.running = false;
                    changed = true;
                }
            }
            if changed {
                let _ = write_workspace_meta(&root, &meta);
            }
        }
    }

    /// 停止某工作区某插件的壁纸镜像；`clear_selection` 为真时同时清空配置里的插件选择。
    pub fn stop_wallpapers_for_plugin(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        clear_selection: bool,
    ) {
        let targets = {
            let tokens = lock_recover(&self.tokens);
            tokens.wallpaper_instances()
        };
        let mut touched = false;
        for entry in targets {
            if entry.workspace_id() != Some(workspace_id) {
                continue;
            }
            if entry.plugin_id().as_ref() != Some(plugin_id) {
                continue;
            }
            self.terminate_wallpaper_entry(&entry);
            touched = true;
        }
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)
        };
        if let Ok(record) = record {
            let root = PathBuf::from(&record.path);
            let mut meta = read_workspace_meta(&root);
            let mut changed = false;
            for config in &mut meta.preferences.wallpapers {
                if config.plugin_id.trim() != plugin_id.as_str() {
                    continue;
                }
                if config.running {
                    config.running = false;
                    changed = true;
                }
                if clear_selection {
                    config.plugin_id.clear();
                    changed = true;
                }
            }
            if changed {
                let _ = write_workspace_meta(&root, &meta);
            }
        }
        if touched || clear_selection {
            self.broadcast_host_event(
                HOST_EVENT_WORKSPACES_CHANGED,
                json!({ "workspace_id": workspace_id.as_str() }),
            );
        }
    }

    /// 停止来自指定挂载源的全部壁纸镜像（移除挂载源时调用）。
    pub fn stop_wallpapers_for_source(&self, source_id: &crate::contract::SourceId) {
        let targets = {
            let tokens = lock_recover(&self.tokens);
            tokens.wallpaper_instances()
        };
        for entry in targets {
            if entry.source() != Some(source_id) {
                continue;
            }
            let workspace_id = entry.workspace_id().cloned();
            let display_id = entry.wallpaper_display_id().map(str::to_string);
            self.terminate_wallpaper_entry(&entry);
            if let (Some(workspace_id), Some(display_id)) = (workspace_id, display_id) {
                self.set_workspace_wallpaper_running(&workspace_id, &display_id, false);
            }
        }
    }

    /// 组装壁纸镜像页面所需的显示器视图：显示器信息、当前工作区配置与运行归属。
    pub fn wallpaper_displays(
        &self,
        workspace_id: &WorkspaceId,
        monitors: &[WallpaperMonitor],
    ) -> anyhow::Result<Vec<WallpaperDisplayView>> {
        let records = {
            let registry = self.workspace.registry();
            if registry.record_or_not_found(workspace_id).is_err() {
                return Err(CogxError::not_found("workspace not found").into());
            }
            registry.records().to_vec()
        };
        let current_record = records
            .iter()
            .find(|record| &record.workspace_id == workspace_id)
            .cloned()
            .ok_or_else(|| CogxError::not_found("workspace not found"))?;
        let current_meta = read_workspace_meta(Path::new(&current_record.path));
        let running: HashMap<String, (WorkspaceId, PluginId)> = {
            let tokens = lock_recover(&self.tokens);
            let mut map: HashMap<String, (WorkspaceId, PluginId)> = HashMap::new();
            for entry in tokens.wallpaper_instances() {
                let (Some(display_id), Some(ws), Some(plugin_id)) = (
                    entry.wallpaper_display_id().map(str::to_string),
                    entry.workspace_id().cloned(),
                    entry.plugin_id(),
                ) else {
                    continue;
                };
                map.insert(display_id, (ws, plugin_id));
            }
            map
        };
        let mut other_owners: HashMap<String, WorkspaceId> = HashMap::new();
        for record in &records {
            if &record.workspace_id == workspace_id {
                continue;
            }
            let meta = read_workspace_meta(Path::new(&record.path));
            for config in &meta.preferences.wallpapers {
                if config.plugin_id.trim().is_empty() {
                    continue;
                }
                other_owners.insert(config.display_id.clone(), record.workspace_id.clone());
            }
        }
        let mut views: Vec<WallpaperDisplayView> = Vec::new();
        for monitor in monitors {
            let config = current_meta
                .preferences
                .wallpapers
                .iter()
                .find(|item| item.display_id == monitor.display_id);
            let selected_plugin = config.and_then(|item| {
                let trimmed = item.plugin_id.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            });
            let scale_percent = config
                .map(|item| item.scale_percent)
                .filter(|value| is_valid_scale(*value))
                .unwrap_or(DEFAULT_WALLPAPER_SCALE_PERCENT);
            let running_entry = running.get(&monitor.display_id);
            let owner_workspace = if selected_plugin.is_some() {
                Some(workspace_id.clone())
            } else if let Some((ws, _)) = running_entry {
                Some(ws.clone())
            } else {
                other_owners.get(&monitor.display_id).cloned()
            };
            let owner_workspace_name = owner_workspace.as_ref().and_then(|id| {
                records
                    .iter()
                    .find(|record| &record.workspace_id == id)
                    .map(|record| record.name.clone())
            });
            views.push(WallpaperDisplayView {
                display_id: monitor.display_id.clone(),
                name: monitor.name.clone(),
                primary: monitor.primary,
                x: monitor.x,
                y: monitor.y,
                width: monitor.width,
                height: monitor.height,
                scale_factor: monitor.scale_factor,
                plugin_id: selected_plugin,
                scale_percent,
                running: running_entry.is_some(),
                running_plugin_id: running_entry
                    .map(|(_, plugin_id)| plugin_id.as_str().to_string()),
                owner_workspace_id: owner_workspace.as_ref().map(|id| id.as_str().to_string()),
                owner_workspace_name,
            });
        }
        Ok(views)
    }

    // 读取指定显示器当前运行的壁纸实例关键信息：工作区、插件、域与窗口标签。
    fn running_wallpaper_on_display(
        &self,
        display_id: &str,
    ) -> Option<(WorkspaceId, PluginId, String, String)> {
        let tokens = lock_recover(&self.tokens);
        let (_, entry) = tokens.find_wallpaper_by_display(display_id)?;
        let workspace_id = entry.workspace_id().cloned()?;
        let plugin_id = entry.plugin_id()?;
        let domain = entry.domain()?;
        let window_label = entry.window_label()?.to_string();
        Some((workspace_id, plugin_id, domain, window_label))
    }

    // 终止指定显示器上的运行壁纸；可选同时请求窗口层关闭窗口。
    fn stop_wallpaper_instance(
        &self,
        display_id: &str,
        close_window: bool,
        result: &str,
    ) -> Option<TokenIdentity> {
        let running = self.running_wallpaper_on_display(display_id)?;
        let (workspace_id, plugin_id, domain, window_label) = running;
        let removed = self.terminate_instance(&domain, None, false, |_| {});
        if close_window {
            self.request_window(WindowRequest::CloseWallpaper {
                domain,
                window_label,
            });
        }
        if let Some(entry) = &removed {
            let log_display = entry.wallpaper_display_id().unwrap_or(display_id);
            self.set_workspace_wallpaper_running(&workspace_id, log_display, false);
            self.logger.log_system(
                "info",
                Some(&workspace_id),
                Some(&plugin_id),
                "wallpaper.lifecycle",
                result,
                Some(format!("display={log_display}").as_str()),
            );
        }
        removed
    }

    // 终止一条壁纸条目对应的运行实例并请求窗口层关闭窗口。
    fn terminate_wallpaper_entry(&self, entry: &TokenIdentity) {
        let Some(domain) = entry.domain() else {
            return;
        };
        let window_label = entry.window_label().unwrap_or_default().to_string();
        let workspace_id = entry.workspace_id().cloned();
        let plugin_id = entry.plugin_id();
        let display_id = entry.wallpaper_display_id().map(str::to_string);
        if self
            .terminate_instance(&domain, None, false, |_| {})
            .is_some()
            && !window_label.is_empty()
        {
            self.request_window(WindowRequest::CloseWallpaper {
                domain,
                window_label,
            });
        }
        if let (Some(workspace_id), Some(display_id)) = (workspace_id, display_id) {
            self.set_workspace_wallpaper_running(&workspace_id, &display_id, false);
            self.logger.log_system(
                "info",
                Some(&workspace_id),
                plugin_id.as_ref(),
                "wallpaper.lifecycle",
                "STOPPED",
                Some(format!("display={display_id}").as_str()),
            );
        }
    }

    // 清理其他工作区里同一显示器的壁纸配置，实现“最后设置者胜出”。
    fn clear_other_wallpaper_owners(&self, workspace_id: &WorkspaceId, display_id: &str) {
        let records: Vec<WorkspaceRecord> = {
            let registry = self.workspace.registry();
            registry.records().to_vec()
        };
        for record in records {
            if &record.workspace_id == workspace_id {
                continue;
            }
            let root = PathBuf::from(&record.path);
            let mut meta = read_workspace_meta(&root);
            let before = meta.preferences.wallpapers.len();
            meta.preferences
                .wallpapers
                .retain(|item| item.display_id != display_id);
            if meta.preferences.wallpapers.len() != before {
                let _ = write_workspace_meta(&root, &meta);
            }
        }
    }

    // 关闭某工作区配置里指定显示器的运行标记；文件不存在或无变化时静默。
    pub(crate) fn set_workspace_wallpaper_running(
        &self,
        workspace_id: &WorkspaceId,
        display_id: &str,
        running: bool,
    ) -> bool {
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)
        };
        let Ok(record) = record else {
            return false;
        };
        let root = PathBuf::from(&record.path);
        let mut meta = read_workspace_meta(&root);
        let mut changed = false;
        for config in &mut meta.preferences.wallpapers {
            if config.display_id == display_id && config.running != running {
                config.running = running;
                changed = true;
            }
        }
        if changed && let Err(error) = write_workspace_meta(&root, &meta) {
            self.logger.log_system(
                "warn",
                Some(workspace_id),
                None,
                "wallpaper.lifecycle",
                "META_SAVE_FAILED",
                Some(error.to_string().as_str()),
            );
        }
        changed
    }

    // 没有任何运行实例时兜底清理各工作区里该显示器的 running 标记。
    fn clear_display_running_flags(&self, display_id: &str) {
        let records: Vec<WorkspaceRecord> = {
            let registry = self.workspace.registry();
            registry.records().to_vec()
        };
        for record in records {
            self.set_workspace_wallpaper_running(&record.workspace_id, display_id, false);
        }
    }

    // 校验壁纸目标插件：必须已安装、非 Weblet、已启用；非内置插件还要求已收藏。
    fn validate_wallpaper_plugin(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<ScannedPlugin> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let scanned = runtime
            .scanned_plugin(plugin_id)
            .ok_or_else(|| CogxError::not_found("plugin is not installed"))?;
        if scanned.meta.weblet.is_some() {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "weblet plugin cannot run as wallpaper",
            )
            .into());
        }
        let source = plugin_id.source()?;
        let is_built_in = source.is_built_in();
        let entry = runtime.entry(plugin_id);
        let enabled = match &entry {
            Some(item) => item.enabled,
            None => is_built_in,
        };
        if !enabled {
            return Err(CogxError::new(ErrorCode::NotSupported, "plugin is disabled").into());
        }
        if !is_built_in {
            let favorited = entry.as_ref().map(|item| item.favorited).unwrap_or(false);
            if !favorited {
                return Err(
                    CogxError::new(ErrorCode::NotSupported, "plugin is not favorited").into(),
                );
            }
        }
        Ok(scanned)
    }
}

// 校验显式传入的缩放比例范围。
fn validate_wallpaper_scale(value: u32) -> anyhow::Result<()> {
    if !is_valid_scale(value) {
        return Err(CogxError::invalid_argument(format!(
            "wallpaper scale must be between {MIN_WALLPAPER_SCALE_PERCENT} and {MAX_WALLPAPER_SCALE_PERCENT}"
        ))
        .into());
    }
    Ok(())
}

// 缩放比例是否在允许范围内。
fn is_valid_scale(value: u32) -> bool {
    (MIN_WALLPAPER_SCALE_PERCENT..=MAX_WALLPAPER_SCALE_PERCENT).contains(&value)
}
