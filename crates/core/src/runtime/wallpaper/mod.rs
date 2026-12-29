//! 壁纸模式：全局显示器槽位、按序号轮转启动、启动恢复与插件/分屏预设的壁纸生命周期。
//!
//! 槽位状态持久化在 `~/.cogx_global/wallpaper.json`；同一显示器同一时刻只运行一个壁纸窗口，
//! 同一插件/预设也只能占据一个显示器槽位（后运行者保留，先运行者停止）。

use crate::CogxError;
use crate::contract::HOST_EVENT_WORKSPACES_CHANGED;
use crate::contract::PluginId;
use crate::contract::PresetId;
use crate::contract::SourceId;
use crate::contract::WallpaperListResult;
use crate::contract::WallpaperMonitor;
use crate::contract::WallpaperSlotTarget;
use crate::contract::WallpaperSlotView;
use crate::contract::WallpaperTargetKind;
use crate::contract::WorkspaceId;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use crate::runtime::window_request::WindowRequest;
use serde_json::json;

/// 解析后的壁纸目标（已校验存在且可运行）。
enum ResolvedTarget {
    /// 普通插件目标。
    Plugin {
        workspace_id: WorkspaceId,
        plugin_id: PluginId,
    },
    /// 分屏预设目标。
    Preset {
        workspace_id: WorkspaceId,
        preset_id: PresetId,
        title: String,
    },
}

impl ResolvedTarget {
    // 对应的槽位目标结构。
    fn slot_target(&self) -> WallpaperSlotTarget {
        match self {
            Self::Plugin {
                workspace_id,
                plugin_id,
                ..
            } => WallpaperSlotTarget {
                workspace_id: workspace_id.clone(),
                kind: WallpaperTargetKind::Plugin,
                target_id: plugin_id.as_str().to_string(),
            },
            Self::Preset {
                workspace_id,
                preset_id,
                ..
            } => WallpaperSlotTarget {
                workspace_id: workspace_id.clone(),
                kind: WallpaperTargetKind::Preset,
                target_id: preset_id.as_str().to_string(),
            },
        }
    }
}

impl CoreRuntime {
    /// 列出全局显示器槽位视图：按序号合并显示器信息、选中目标名称与实际运行状态。
    pub fn wallpaper_slots(&self, monitors: &[WallpaperMonitor]) -> WallpaperListResult {
        let store_slots = {
            let store = lock_recover(&self.wallpaper_slots);
            store.slots().to_vec()
        };
        let records = {
            let registry = self.workspace.registry();
            registry.records().to_vec()
        };
        let mut views: Vec<WallpaperSlotView> = Vec::new();
        for (offset, monitor) in monitors.iter().enumerate() {
            let index = (offset as u32) + 1;
            let config = store_slots
                .iter()
                .find(|slot| slot.display_id == monitor.display_id);
            let target = config.and_then(|slot| slot.target.clone());
            let running = self.wallpaper_running_on_display(&monitor.display_id);
            let (workspace_name, target_title) = match &target {
                Some(target) => {
                    let workspace_name = records
                        .iter()
                        .find(|record| record.workspace_id == target.workspace_id)
                        .map(|record| record.name.clone());
                    let title = self.resolve_target_title(target);
                    (workspace_name, title)
                }
                None => (None, None),
            };
            views.push(WallpaperSlotView {
                index,
                display_id: monitor.display_id.clone(),
                name: monitor.name.clone(),
                primary: monitor.primary,
                x: monitor.x,
                y: monitor.y,
                width: monitor.width,
                height: monitor.height,
                scale_factor: monitor.scale_factor,
                target,
                workspace_name,
                target_title,
                running,
            });
        }
        WallpaperListResult { slots: views }
    }

    /// 保存指定显示器槽位目标；清空或更换目标时先停止当前运行中的壁纸。
    pub fn set_wallpaper_slot(
        &self,
        display_id: &str,
        target: Option<WallpaperSlotTarget>,
    ) -> anyhow::Result<()> {
        if display_id.trim().is_empty() {
            return Err(CogxError::invalid_argument("display id must not be empty").into());
        }
        let resolved = match target {
            Some(target) => Some(self.validate_wallpaper_target(&target)?),
            None => None,
        };
        let current_running_target = self.wallpaper_target_on_display(display_id);
        let next_target = resolved.as_ref().map(ResolvedTarget::slot_target);
        if self.wallpaper_running_on_display(display_id) && current_running_target != next_target {
            self.stop_wallpaper_on_display(display_id, true, false, "REPLACED")?;
        }
        {
            let mut store = lock_recover(&self.wallpaper_slots);
            store.set_target(display_id, next_target)?;
        }
        self.broadcast_host_event(
            HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "display_id": display_id }),
        );
        Ok(())
    }

    /// 在指定显示器启动槽位里选中的壁纸目标。
    pub fn start_wallpaper_slot(&self, display_id: &str) -> anyhow::Result<()> {
        let target = {
            let store = lock_recover(&self.wallpaper_slots);
            store.slot(display_id).and_then(|slot| slot.target.clone())
        };
        let Some(target) = target else {
            return Err(CogxError::invalid_argument("wallpaper target is not selected").into());
        };
        let resolved = self.validate_wallpaper_target(&target)?;
        self.start_wallpaper_resolved(resolved, display_id, None)?;
        Ok(())
    }

    /// 停止指定显示器的壁纸实例，保留槽位选中目标与停止状态。
    pub fn stop_wallpaper_slot(&self, display_id: &str) -> anyhow::Result<()> {
        self.stop_wallpaper_on_display(display_id, true, false, "STOPPED")?;
        self.broadcast_host_event(
            HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "display_id": display_id }),
        );
        Ok(())
    }

    /// 按槽位序号轮转，以壁纸模式启动插件或分屏预设（快捷入口）。
    pub fn start_wallpaper_target(
        &self,
        workspace_id: &WorkspaceId,
        kind: WallpaperTargetKind,
        target_id: &str,
        monitors: &[WallpaperMonitor],
    ) -> anyhow::Result<()> {
        if monitors.is_empty() {
            return Err(CogxError::not_found("no display is available").into());
        }
        let target = WallpaperSlotTarget {
            workspace_id: workspace_id.clone(),
            kind,
            target_id: target_id.to_string(),
        };
        let resolved = self.validate_wallpaper_target(&target)?;
        if let Some(display_id) = self.wallpaper_display_for_target(&target)
            && self.wallpaper_running_on_display(&display_id)
        {
            // 目标已在壁纸模式运行：不重复占用其它槽位。
            return Ok(());
        }
        let running_displays = self.running_wallpaper_displays();
        let count = monitors.len() as u32;
        let last_slot = {
            let store = lock_recover(&self.wallpaper_slots);
            store.last_slot()
        };
        let mut chosen_index: Option<u32> = None;
        let mut fallback_index: Option<u32> = None;
        for step in 1..=count {
            let candidate = ((last_slot + step - 1) % count) + 1;
            if fallback_index.is_none() {
                fallback_index = Some(candidate);
            }
            let Some(monitor) = monitors.get((candidate - 1) as usize) else {
                continue;
            };
            if !running_displays.contains(&monitor.display_id) {
                chosen_index = Some(candidate);
                break;
            }
        }
        let slot_index = chosen_index
            .or(fallback_index)
            .ok_or_else(|| CogxError::not_found("no display is available"))?;
        let monitor = monitors
            .get((slot_index - 1) as usize)
            .ok_or_else(|| CogxError::not_found("display is unavailable"))?;
        self.start_wallpaper_resolved(resolved, &monitor.display_id, Some(slot_index))?;
        Ok(())
    }

    /// 应用启动时按全局槽位状态恢复运行中的壁纸：显示器缺失或目标不可用时只复位运行标记并记日志。
    pub fn restore_wallpapers(&self, monitors: &[WallpaperMonitor]) {
        let entries = {
            let store = lock_recover(&self.wallpaper_slots);
            store.slots().to_vec()
        };
        for slot in entries {
            if !slot.running {
                continue;
            }
            let available = monitors
                .iter()
                .any(|monitor| monitor.display_id == slot.display_id);
            if !available {
                let _ = self.stop_wallpaper_on_display(
                    &slot.display_id,
                    true,
                    false,
                    "RESTORE_SKIPPED",
                );
                self.logger.log_system(
                    "warn",
                    None,
                    None,
                    "wallpaper.lifecycle",
                    "RESTORE_SKIPPED",
                    Some(format!("display={} unavailable", slot.display_id).as_str()),
                );
                continue;
            }
            let Some(target) = slot.target.clone() else {
                let _ = self.stop_wallpaper_on_display(
                    &slot.display_id,
                    true,
                    false,
                    "RESTORE_SKIPPED",
                );
                continue;
            };
            let result = self
                .validate_wallpaper_target(&target)
                .and_then(|resolved| {
                    self.start_wallpaper_resolved(resolved, &slot.display_id, None)
                });
            if let Err(error) = result {
                let _ = lock_recover(&self.wallpaper_slots).mark_stopped(&slot.display_id);
                self.logger.log_system(
                    "warn",
                    Some(&target.workspace_id),
                    None,
                    "wallpaper.lifecycle",
                    "RESTORE_FAILED",
                    Some(format!("display={} {error}", slot.display_id).as_str()),
                );
            }
        }
    }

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

mod start;
