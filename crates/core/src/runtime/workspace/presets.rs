//! 分屏预设管理：列表、保存、删除、打开、占位槽位确认重启与批量启动。

use crate::CogxError;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginView;
use crate::contract::Preset;
use crate::contract::PresetId;
use crate::contract::PresetInput;
use crate::contract::PresetPlace;
use crate::contract::PresetView;
use crate::contract::WallpaperMonitor;
use crate::contract::WallpaperTargetKind;
use crate::contract::WorkspaceId;
use crate::identity::HostCapability;
use tokio::sync::oneshot;

use crate::lock_recover;
use crate::runtime::state::BatchItem;
use crate::runtime::state::CoreRuntime;
use crate::runtime::state::PluginStopScope;
use crate::runtime::state::WakePlacement;
use crate::runtime::state::notify::PendingConfirm;
use crate::runtime::window_request::WindowRequest;

/// 槽位重新打开的第一步结果：已完成，或需要等待宿主确认窗返回。
pub enum PresetReopenStep {
    /// 已完成（直接打开、已在目标槽位或无窗口层直接重启）。
    Finished(Box<PluginView>),
    /// 已弹确认窗，调用方等待接收端拿到确认结果后再调用第二步。
    AwaitConfirm { receiver: oneshot::Receiver<bool> },
}

impl CoreRuntime {
    /// 列出工作区分屏预设及其运行状态。
    pub fn list_presets(&self, workspace_id: &WorkspaceId) -> anyhow::Result<Vec<PresetView>> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let presets: Vec<Preset> = {
            let store = lock_recover(&runtime.preset_store);
            store.presets().to_vec()
        };
        let capabilities = {
            let tokens = lock_recover(&self.tokens);
            tokens.capability_entries(workspace_id)
        };
        let mut views: Vec<PresetView> = Vec::new();
        for preset in presets {
            let mut running = false;
            let mut running_place = None;
            for (_, entry) in &capabilities {
                if matches!(
                    entry.capability(),
                    Some(HostCapability::Preset(id)) if id == &preset.preset_id
                ) {
                    running = true;
                    running_place = Some(if entry.embedded() {
                        PresetPlace::Embedded
                    } else if entry.display_id().is_some() {
                        PresetPlace::Wallpaper
                    } else {
                        PresetPlace::Window
                    });
                    break;
                }
            }
            views.push(build_preset_view(&preset, running, running_place));
        }
        Ok(views)
    }

    /// 保存分屏预设：校验 Weblet 只能进 Solo 槽；写盘成功后返回最新视图。
    pub fn save_preset(
        &self,
        workspace_id: &WorkspaceId,
        input: PresetInput,
    ) -> anyhow::Result<PresetView> {
        if input.mode == PluginMode::Wallpaper {
            return Err(CogxError::invalid_argument(
                "wallpaper is a temporary preset run mode and cannot be saved as default",
            )
            .into());
        }
        let runtime = self.workspace_data_runtime(workspace_id)?;
        runtime.rescan()?;
        let scanned = runtime.scanned_snapshot();
        crate::preset::validate_weblet_slot_placement(&input, |plugin_id| {
            scanned
                .get(plugin_id)
                .map(|plugin| plugin.meta.weblet.is_some())
                .unwrap_or(false)
        })?;
        let saved = {
            let mut store = lock_recover(&runtime.preset_store);
            store.save(input)?
        };
        self.notify_presets_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "preset.manage",
            "SAVED",
            Some(format!("preset_id={}", saved.preset_id.as_str()).as_str()),
        );
        let view = self.preset_view_from_list(workspace_id, &saved.preset_id)?;
        Ok(view)
    }

    /// 删除分屏预设：关闭独立预设窗、撤销预设能力令牌并清理插件归属。
    pub fn delete_preset(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> anyhow::Result<bool> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let removed = {
            let mut store = lock_recover(&runtime.preset_store);
            store.delete(preset_id)?
        };
        if !removed {
            return Ok(false);
        }
        self.close_preset_views(workspace_id, preset_id);
        self.revoke_preset_capability(workspace_id, preset_id);
        self.clear_wallpaper_slots_for_preset(workspace_id, preset_id);
        self.remove_preset_tab(workspace_id, preset_id);
        let affected = self.preset_plugin_ids(workspace_id, preset_id);
        for plugin_id in affected {
            let token = {
                let tokens = lock_recover(&self.tokens);
                tokens
                    .find_plugin(workspace_id, &plugin_id)
                    .map(|(token, _)| token)
            };
            if let Some(token) = token {
                let mut tokens = lock_recover(&self.tokens);
                tokens.update_entry(&token, |entry| {
                    if let Some(plugin) = entry.as_plugin_mut() {
                        plugin.preset_id = None;
                    }
                });
            }
        }
        self.notify_presets_changed(workspace_id);
        self.notify_plugins_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "preset.manage",
            "DELETED",
            Some(format!("preset_id={}", preset_id.as_str()).as_str()),
        );
        Ok(true)
    }

    /// 关闭工作区内全部已打开的分屏预设：逐个关闭承载窗口、撤销能力并终止归属插件。
    pub fn close_all_presets(&self, workspace_id: &WorkspaceId) -> usize {
        let preset_ids: Vec<PresetId> = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .capability_entries(workspace_id)
                .into_iter()
                .filter_map(|(_, entry)| match entry.capability() {
                    Some(HostCapability::Preset(preset_id)) => Some(preset_id.clone()),
                    _ => None,
                })
                .collect()
        };
        let mut count = 0usize;
        for preset_id in preset_ids {
            if self.close_preset(workspace_id, &preset_id).is_ok() {
                count += 1;
            }
        }
        count
    }

    /// 关闭分屏预设：撤销预设能力、终止归属该预设的插件实例并广播刷新。
    pub fn close_preset(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> anyhow::Result<PresetView> {
        self.workspace_runtime(workspace_id)?;
        self.close_preset_views(workspace_id, preset_id);
        self.revoke_preset_capability(workspace_id, preset_id);
        self.stop_plugins(
            workspace_id,
            &PluginStopScope::Preset {
                preset_id: preset_id.clone(),
            },
        );
        self.remove_preset_tab(workspace_id, preset_id);
        self.notify_presets_changed(workspace_id);
        self.notify_plugins_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "preset.lifecycle",
            "CLOSED",
            Some(format!("preset_id={}", preset_id.as_str()).as_str()),
        );
        self.preset_view_from_list(workspace_id, preset_id)
    }

    // 关闭预设当前承载窗口：壁纸窗口发 CloseWallpaper 并复位槽位运行标记，独立窗发 ClosePresets。
    fn close_preset_views(&self, workspace_id: &WorkspaceId, preset_id: &PresetId) {
        let capability = {
            let tokens = lock_recover(&self.tokens);
            tokens.find_capability(workspace_id, &HostCapability::Preset(preset_id.clone()))
        };
        let Some((_, entry)) = capability else {
            return;
        };
        if entry.embedded() {
            return;
        }
        if let Some(display_id) = entry.display_id() {
            let window_label = entry.window_label().unwrap_or_default().to_string();
            if !window_label.is_empty() {
                self.request_window(WindowRequest::CloseWallpaper { window_label });
            }
            let _ = self.with_wallpaper_slots(|store| store.set_running(display_id, false));
            return;
        }
        self.request_window(WindowRequest::ClosePresets {
            workspace_id: workspace_id.clone(),
            preset_id: preset_id.clone(),
        });
    }

    // 收集当前归属指定预设的运行实例插件标识。
    pub(crate) fn preset_plugin_ids(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> Vec<PluginId> {
        let tokens = lock_recover(&self.tokens);
        let mut items: Vec<PluginId> = Vec::new();
        for entry in tokens.plugin_instances() {
            if entry.workspace_id() == Some(workspace_id)
                && entry.preset_id() == Some(preset_id)
                && let Some(plugin_id) = entry.plugin_id()
            {
                items.push(plugin_id);
            }
        }
        items
    }

    /// 打开分屏预设：未打开时建立承载位置并批量启动槽位，已打开时聚焦现有视口。
    pub fn open_preset(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> anyhow::Result<PresetView> {
        self.open_preset_with_mode(workspace_id, preset_id, None)
    }

    /// 按目标模式运行分屏预设：缺省沿用保存模式，wallpaper 走全局槽位轮转。
    pub fn run_preset_mode(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
        mode: Option<PluginMode>,
        monitors: &[WallpaperMonitor],
    ) -> anyhow::Result<PresetView> {
        if mode == Some(PluginMode::Wallpaper) {
            self.start_wallpaper_target(
                workspace_id,
                WallpaperTargetKind::Preset,
                preset_id.as_str(),
                monitors,
            )?;
            return self.preset_view_from_list(workspace_id, preset_id);
        }
        self.open_preset_with_mode(workspace_id, preset_id, mode)
    }

    /// 以指定临时的 dock / solo 模式打开分屏预设（不修改预设保存的默认打开方式）。
    pub fn open_preset_with_mode(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
        mode_override: Option<PluginMode>,
    ) -> anyhow::Result<PresetView> {
        if mode_override == Some(PluginMode::Wallpaper) {
            return Err(CogxError::invalid_argument(
                "wallpaper preset must be started through a wallpaper display slot",
            )
            .into());
        }
        let runtime = self.workspace_runtime(workspace_id)?;
        let preset = {
            let store = lock_recover(&runtime.preset_store);
            store.get(preset_id).cloned()
        };
        let Some(preset) = preset else {
            return Err(CogxError::not_found("preset not found").into());
        };
        let existing_place = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_capability(workspace_id, &HostCapability::Preset(preset_id.clone()))
                .map(|(_, entry)| {
                    if entry.embedded() {
                        PresetPlace::Embedded
                    } else if entry.display_id().is_some() {
                        PresetPlace::Wallpaper
                    } else {
                        PresetPlace::Window
                    }
                })
        };
        if let Some(place) = existing_place {
            let target_place = match mode_override {
                Some(PluginMode::Dock) => PresetPlace::Embedded,
                Some(PluginMode::Solo) => PresetPlace::Window,
                _ => place,
            };
            if place == target_place || (mode_override.is_none() && place != PresetPlace::Wallpaper)
            {
                match place {
                    PresetPlace::Wallpaper => {
                        return self.preset_view_from_list(workspace_id, preset_id);
                    }
                    PresetPlace::Embedded => {
                        self.request_window(WindowRequest::OpenWorkspace {
                            workspace_id: workspace_id.clone(),
                            name: self.workspace_display_name(workspace_id),
                        });
                        self.ensure_preset_tab(workspace_id, preset_id, &preset.name, true);
                        self.notify_preset_focus(workspace_id, preset_id);
                    }
                    PresetPlace::Window => {
                        self.request_window(WindowRequest::FocusPreset {
                            workspace_id: workspace_id.clone(),
                            preset_id: preset_id.clone(),
                        });
                    }
                }
                return self.preset_view_from_list(workspace_id, preset_id);
            }
            // 切换到另一承载形态：先关闭旧视口与槽位实例；从壁纸模式切走时清空原显示器槽位选择。
            let _ = self.close_preset(workspace_id, preset_id);
            if place == PresetPlace::Wallpaper {
                self.clear_wallpaper_slots_for_preset(workspace_id, preset_id);
            }
        }
        let target_mode = match mode_override {
            Some(mode) => mode,
            None => match preset.mode {
                PluginMode::Wallpaper => PluginMode::Solo,
                other => other,
            },
        };
        match target_mode {
            PluginMode::Dock => {
                self.ensure_preset_embedded_capability(workspace_id, preset_id)?;
                self.request_window(WindowRequest::OpenWorkspace {
                    workspace_id: workspace_id.clone(),
                    name: self.workspace_display_name(workspace_id),
                });
                self.ensure_preset_tab(workspace_id, preset_id, &preset.name, true);
                self.notify_preset_focus(workspace_id, preset_id);
            }
            PluginMode::Solo | PluginMode::Wallpaper => {
                self.ensure_preset_window_token(workspace_id, preset_id)?;
                self.request_window(WindowRequest::OpenPresets {
                    workspace_id: workspace_id.clone(),
                    preset_id: preset_id.clone(),
                    title: preset.name.clone(),
                });
            }
        }
        // 槽位启动顺序：普通槽从左到右从上到下，再 Solo 槽按数组顺序。
        let items = preset_batch_items(&preset, true);
        self.notify_presets_changed(workspace_id);
        self.start_plugins_batch(workspace_id, items);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "preset.lifecycle",
            "OPENED",
            Some(format!("preset_id={}", preset_id.as_str()).as_str()),
        );
        self.preset_view_from_list(workspace_id, preset_id)
    }

    /// 分屏预设槽位占位页【在此处重新打开】第一步：直接完成，或弹确认窗并返回等待中的接收端。
    pub fn begin_preset_reopen(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PresetReopenStep> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let placement = self.resolve_preset_slot_placement(&runtime, preset_id, plugin_id)?;
        let target_mode = match &placement {
            WakePlacement::PresetPanel { .. } => PluginMode::Dock,
            WakePlacement::PresetSolo { .. } => PluginMode::Solo,
            WakePlacement::Default => {
                return Err(CogxError::invalid_argument("preset placement is required").into());
            }
        };
        let options = self.wake_options_for_placement(workspace_id, &placement, true)?;
        let existing = {
            let tokens = lock_recover(&self.tokens);
            tokens.find_plugin(workspace_id, plugin_id)
        };
        let Some((_, entry)) = existing else {
            let view = self.open_plugin_internal(workspace_id, plugin_id, options)?;
            return Ok(PresetReopenStep::Finished(Box::new(view)));
        };
        // 已在目标预设与目标形态运行：直接原地重启刷新承载页面，保证重新完成 ready 握手。
        if entry.preset_id() == Some(preset_id) && entry.plugin_mode() == Some(target_mode) {
            let view = self.restart_plugin_with_options(workspace_id, plugin_id, options)?;
            return Ok(PresetReopenStep::Finished(Box::new(view)));
        }
        if !self.has_window_layer() {
            let view = self.restart_plugin_with_options(workspace_id, plugin_id, options)?;
            return Ok(PresetReopenStep::Finished(Box::new(view)));
        }
        let request_id = self.next_notification_id();
        let (sender, receiver) = oneshot::channel();
        self.insert_pending_confirm(
            request_id.clone(),
            PendingConfirm {
                workspace_id: workspace_id.clone(),
                plugin_id: plugin_id.clone(),
                sender,
            },
        );
        let source_label = self.plugin_source_label(workspace_id, plugin_id);
        self.request_window(WindowRequest::OpenConfirm {
            request_id,
            workspace_id: workspace_id.clone(),
            plugin_id: plugin_id.clone(),
            title: String::new(),
            message: String::new(),
            confirm_text: String::new(),
            cancel_text: String::new(),
            source_label,
            host_kind: Some("preset_reopen".to_string()),
        });
        Ok(PresetReopenStep::AwaitConfirm { receiver })
    }

    /// 分屏预设槽位重新打开第二步：按确认结果重启到槽位，或返回当前插件视图。
    pub fn finish_preset_reopen(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
        plugin_id: &PluginId,
        confirmed: bool,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        if !confirmed {
            return self.build_plugin_view_for(&runtime, workspace_id, plugin_id);
        }
        // 确认期间状态可能变化，重新计算槽位与承载窗口，避免使用过期参数。
        let placement = self.resolve_preset_slot_placement(&runtime, preset_id, plugin_id)?;
        let options = self.wake_options_for_placement(workspace_id, &placement, true)?;
        self.restart_plugin_with_options(workspace_id, plugin_id, options)
    }

    // 校验插件是否属于该预设并换算启动位置。
    fn resolve_preset_slot_placement(
        &self,
        runtime: &crate::runtime::workspace::WorkspaceRuntime,
        preset_id: &PresetId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<WakePlacement> {
        let preset = {
            let store = lock_recover(&runtime.preset_store);
            store.get(preset_id).cloned()
        };
        let Some(preset) = preset else {
            return Err(CogxError::not_found("preset not found").into());
        };
        if preset
            .panel_slots
            .iter()
            .any(|slot| slot.as_ref() == Some(plugin_id))
        {
            return Ok(WakePlacement::PresetPanel {
                preset_id: preset_id.clone(),
            });
        }
        if preset.solo_slots.iter().any(|item| item == plugin_id) {
            return Ok(WakePlacement::PresetSolo {
                preset_id: preset_id.clone(),
            });
        }
        Err(CogxError::invalid_argument("plugin is not in this preset").into())
    }

    // 从列表视图中取单个预设视图。
    fn preset_view_from_list(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> anyhow::Result<PresetView> {
        let views = self.list_presets(workspace_id)?;
        for view in views {
            if &view.preset_id == preset_id {
                return Ok(view);
            }
        }
        Err(CogxError::not_found("preset not found").into())
    }
}

/// 按预设槽位构造批量启动项：普通槽在前、可选追加 Solo 槽。
pub(crate) fn preset_batch_items(preset: &Preset, include_solo: bool) -> Vec<BatchItem> {
    let mut items: Vec<BatchItem> = Vec::new();
    for slot in &preset.panel_slots {
        let Some(plugin_id) = slot else {
            continue;
        };
        items.push(BatchItem {
            plugin_id: plugin_id.clone(),
            placement: WakePlacement::PresetPanel {
                preset_id: preset.preset_id.clone(),
            },
        });
    }
    if include_solo {
        for plugin_id in &preset.solo_slots {
            items.push(BatchItem {
                plugin_id: plugin_id.clone(),
                placement: WakePlacement::PresetSolo {
                    preset_id: preset.preset_id.clone(),
                },
            });
        }
    }
    items
}

// 按预设配置与运行状态拼装视图。
fn build_preset_view(
    preset: &Preset,
    running: bool,
    running_place: Option<PresetPlace>,
) -> PresetView {
    PresetView {
        preset_id: preset.preset_id.clone(),
        name: preset.name.clone(),
        mode: preset.mode,
        layout: preset.layout,
        panel_slots: preset.panel_slots.clone(),
        solo_slots: preset.solo_slots.clone(),
        running,
        running_place,
    }
}
