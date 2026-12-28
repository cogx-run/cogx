//! 壁纸镜像生命周期：启动恢复、窗口销毁兜底与按工作区/插件/挂载源批量停止。

use std::path::PathBuf;

use crate::contract::HOST_EVENT_WORKSPACES_CHANGED;
use crate::contract::PluginId;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::identity::TokenIdentity;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use crate::runtime::window_request::WindowRequest;
use crate::workspace::read_workspace_meta;
use crate::workspace::write_workspace_meta;
use serde_json::json;

impl CoreRuntime {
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
        let workspace_id = entry.workspace_id().cloned();
        if self.end_wallpaper_entry(&entry, false, "WINDOW_CLOSED")
            && let Some(workspace_id) = workspace_id
        {
            self.broadcast_host_event(
                HOST_EVENT_WORKSPACES_CHANGED,
                json!({ "workspace_id": workspace_id.as_str() }),
            );
        }
    }

    /// 停止指定工作区的全部壁纸镜像（工作区注销、移动、重定位时调用）。
    pub fn stop_workspace_wallpapers(&self, workspace_id: &WorkspaceId) {
        let targets = self.wallpaper_entries();
        for entry in targets {
            if entry.workspace_id() == Some(workspace_id) {
                self.end_wallpaper_entry(&entry, true, "STOPPED");
            }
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
        let mut touched = false;
        for entry in self.wallpaper_entries() {
            if entry.workspace_id() != Some(workspace_id)
                || entry.plugin_id().as_ref() != Some(plugin_id)
            {
                continue;
            }
            self.end_wallpaper_entry(&entry, true, "STOPPED");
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
    pub fn stop_wallpapers_for_source(&self, source_id: &SourceId) {
        for entry in self.wallpaper_entries() {
            if entry.source() == Some(source_id) {
                self.end_wallpaper_entry(&entry, true, "STOPPED");
            }
        }
    }

    // 终止指定显示器上的运行壁纸；可选同时请求窗口层关闭窗口。
    pub(super) fn stop_wallpaper_instance(
        &self,
        display_id: &str,
        close_window: bool,
        result: &str,
    ) -> bool {
        let target = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_wallpaper_by_display(display_id)
                .map(|(_, entry)| entry)
        };
        match target {
            Some(entry) => self.end_wallpaper_entry(&entry, close_window, result),
            None => false,
        }
    }

    // 统一终止一条壁纸实例：吊销令牌、可选关窗、清运行标记并写日志；返回是否真的结束了实例。
    pub(crate) fn end_wallpaper_entry(
        &self,
        entry: &TokenIdentity,
        close_window: bool,
        result: &str,
    ) -> bool {
        let Some(domain) = entry.domain() else {
            return false;
        };
        let window_label = entry.window_label().unwrap_or_default().to_string();
        let workspace_id = entry.workspace_id().cloned();
        let plugin_id = entry.plugin_id();
        let display_id = entry.wallpaper_display_id().map(str::to_string);
        if self
            .terminate_instance(&domain, None, false, |_| {})
            .is_none()
        {
            return false;
        }
        if close_window && !window_label.is_empty() {
            self.request_window(WindowRequest::CloseWallpaper { window_label });
        }
        if let (Some(workspace_id), Some(display_id)) = (workspace_id, display_id) {
            self.set_workspace_wallpaper_running(&workspace_id, &display_id, false);
            self.logger.log_system(
                "info",
                Some(&workspace_id),
                plugin_id.as_ref(),
                "wallpaper.lifecycle",
                result,
                Some(format!("display={display_id}").as_str()),
            );
        }
        true
    }

    // 读取全部运行中的壁纸条目快照，供批量停止筛选。
    fn wallpaper_entries(&self) -> Vec<TokenIdentity> {
        let tokens = lock_recover(&self.tokens);
        tokens.wallpaper_instances()
    }
}
