//! 壁纸停止与清理：窗口销毁兜底、按插件/预设/来源/工作区清空槽位与显示器停止。

use crate::contract::HOST_EVENT_WORKSPACES_CHANGED;
use crate::contract::PluginId;
use crate::contract::PresetId;
use crate::contract::SourceId;
use crate::contract::WallpaperTargetKind;
use crate::contract::WorkspaceId;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use crate::runtime::window_request::WindowRequest;
use serde_json::json;

impl CoreRuntime {
    /// 壁纸窗口销毁后兜底停止对应实例并复位运行标记。
    pub fn handle_wallpaper_window_closed(&self, display_id: &str, window_label: &str) {
        let plugin_entry = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_wallpaper_by_display(display_id)
                .filter(|(_, entry)| entry.window_label() == Some(window_label))
                .map(|(_, entry)| entry)
        };
        if let Some(entry) = plugin_entry {
            if let Some(domain) = entry.domain() {
                let workspace_id = entry.workspace_id().cloned();
                let plugin_id = entry.plugin_id();
                self.terminate_instance(&domain, None, false, |_| {});
                let _ = self.with_wallpaper_slots(|store| store.set_running(display_id, false));
                if let Some(workspace_id) = workspace_id {
                    self.notify_plugins_changed(&workspace_id);
                    if let Some(plugin_id) = plugin_id {
                        self.clear_plugin_tab_for_wallpaper(&workspace_id, &plugin_id);
                    }
                }
            }
            self.broadcast_host_event(
                HOST_EVENT_WORKSPACES_CHANGED,
                json!({ "display_id": display_id }),
            );
            return;
        }
        if let Some(workspace_id) = self.preset_wallpaper_workspace(display_id, window_label) {
            self.stop_preset_wallpaper_instance(&workspace_id, display_id, window_label, false);
            self.broadcast_host_event(
                HOST_EVENT_WORKSPACES_CHANGED,
                json!({ "display_id": display_id }),
            );
        }
    }

    /// 取消添加/禁用/删除插件时停止对应壁纸并清空槽位选择。
    pub fn clear_wallpaper_slots_for_plugin(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) {
        let display_ids = self.displays_matching_target(
            workspace_id,
            WallpaperTargetKind::Plugin,
            plugin_id.as_str(),
        );
        for display_id in &display_ids {
            let _ = self.stop_wallpaper_on_display(display_id, true, true, "STOPPED");
        }
        let _ = self.with_wallpaper_slots(|store| {
            store.clear_matching(|slot| {
                matches!(
                    &slot.target,
                    Some(target)
                        if target.workspace_id == *workspace_id
                            && target.kind == WallpaperTargetKind::Plugin
                            && target.target_id == plugin_id.as_str()
                )
            })
        });
        if !display_ids.is_empty() {
            self.broadcast_host_event(
                HOST_EVENT_WORKSPACES_CHANGED,
                json!({ "workspace_id": workspace_id.as_str() }),
            );
        }
    }

    /// 删除分屏预设时停止其壁纸并清空槽位选择。
    pub fn clear_wallpaper_slots_for_preset(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) {
        let display_ids = self.displays_matching_target(
            workspace_id,
            WallpaperTargetKind::Preset,
            preset_id.as_str(),
        );
        for display_id in &display_ids {
            let _ = self.stop_wallpaper_on_display(display_id, true, true, "STOPPED");
        }
        let _ = self.with_wallpaper_slots(|store| {
            store.clear_matching(|slot| {
                matches!(
                    &slot.target,
                    Some(target)
                        if target.workspace_id == *workspace_id
                            && target.kind == WallpaperTargetKind::Preset
                            && target.target_id == preset_id.as_str()
                )
            })
        });
    }

    /// 移除挂载源时清空该来源插件的所有壁纸槽位并停止运行实例。
    pub fn clear_wallpaper_slots_for_source(&self, source_id: &SourceId) {
        let entries = {
            let store = lock_recover(&self.wallpaper_slots);
            store.slots().to_vec()
        };
        let mut matched_displays: Vec<String> = Vec::new();
        for slot in entries {
            let Some(target) = &slot.target else {
                continue;
            };
            if target.kind != WallpaperTargetKind::Plugin {
                continue;
            }
            let Ok(plugin_id) = PluginId::parse(&target.target_id) else {
                continue;
            };
            let Ok(source) = plugin_id.source() else {
                continue;
            };
            if source == *source_id {
                matched_displays.push(slot.display_id.clone());
            }
        }
        for display_id in &matched_displays {
            let _ = self.stop_wallpaper_on_display(display_id, true, true, "STOPPED");
        }
        let _ = self.with_wallpaper_slots(|store| {
            store.clear_matching(|slot| {
                let Some(target) = &slot.target else {
                    return false;
                };
                if target.kind != WallpaperTargetKind::Plugin {
                    return false;
                }
                PluginId::parse(&target.target_id)
                    .ok()
                    .and_then(|plugin_id| plugin_id.source().ok())
                    .map(|source| source == *source_id)
                    .unwrap_or(false)
            })
        });
    }

    /// 工作区注销/移动等场景：停止并清空该工作区的所有壁纸槽位。
    pub fn clear_wallpaper_slots_for_workspace(&self, workspace_id: &WorkspaceId) {
        let entries = {
            let store = lock_recover(&self.wallpaper_slots);
            store.slots().to_vec()
        };
        for slot in entries {
            let Some(target) = &slot.target else {
                continue;
            };
            if target.workspace_id == *workspace_id {
                let _ = self.stop_wallpaper_on_display(&slot.display_id, true, true, "STOPPED");
            }
        }
        let _ = self.with_wallpaper_slots(|store| {
            store.clear_matching(|slot| {
                slot.target
                    .as_ref()
                    .map(|target| target.workspace_id == *workspace_id)
                    .unwrap_or(false)
            })
        });
    }

    /// 关闭指定显示器上的壁纸实例；可选同时请求窗口层关闭窗口、清空槽位选择。
    pub(crate) fn stop_wallpaper_on_display(
        &self,
        display_id: &str,
        close_window: bool,
        clear_selection: bool,
        result: &str,
    ) -> anyhow::Result<bool> {
        let mut stopped = false;
        let plugin_entry = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_wallpaper_by_display(display_id)
                .map(|(_, entry)| entry)
        };
        if let Some(entry) = plugin_entry
            && let Some(domain) = entry.domain()
        {
            let workspace_id = entry.workspace_id().cloned();
            let plugin_id = entry.plugin_id();
            let window_label = entry.window_label().unwrap_or_default().to_string();
            self.terminate_instance(&domain, None, false, |_| {});
            if close_window && !window_label.is_empty() {
                self.request_window(WindowRequest::CloseWallpaper { window_label });
            }
            stopped = true;
            if let Some(workspace_id) = workspace_id {
                if let Some(plugin_id_ref) = &plugin_id {
                    self.clear_plugin_tab_for_wallpaper(&workspace_id, plugin_id_ref);
                }
                self.logger.log_system(
                    "info",
                    Some(&workspace_id),
                    plugin_id.as_ref(),
                    "wallpaper.lifecycle",
                    result,
                    Some(format!("display={display_id}").as_str()),
                );
                self.notify_plugins_changed(&workspace_id);
            }
        }
        let preset_entry = {
            let tokens = lock_recover(&self.tokens);
            tokens.find_preset_wallpaper_by_display(display_id)
        };
        if let Some((_, entry)) = preset_entry
            && let Some(workspace_id) = entry.workspace_id().cloned()
        {
            let window_label = entry.window_label().unwrap_or_default().to_string();
            self.stop_preset_wallpaper_instance(
                &workspace_id,
                display_id,
                &window_label,
                close_window,
            );
            stopped = true;
        }
        {
            let mut store = lock_recover(&self.wallpaper_slots);
            if clear_selection {
                store.clear_slot(display_id)?;
            } else {
                store.set_running(display_id, false)?;
            }
        }
        Ok(stopped)
    }
}
