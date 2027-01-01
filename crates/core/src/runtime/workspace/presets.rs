//! 分屏预设管理：列表、保存、删除、打开、占位槽位确认重启与批量启动。

use crate::CogxError;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::Preset;
use crate::contract::PresetId;
use crate::contract::PresetInput;
use crate::contract::PresetPlace;
use crate::contract::PresetView;
use crate::contract::WallpaperMonitor;
use crate::contract::WallpaperTargetKind;
use crate::contract::WorkspaceId;
use crate::identity::HostCapability;
use crate::identity::TokenIdentity;

use crate::lock_recover;
use crate::runtime::state::BatchItem;
use crate::runtime::state::CoreRuntime;
use crate::runtime::state::PluginStopScope;
use crate::runtime::state::WakePlacement;
use crate::runtime::window_request::WindowRequest;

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
            let running_place =
                capabilities
                    .iter()
                    .find_map(|(_, entry)| match entry.capability() {
                        Some(HostCapability::Preset(id)) if id == &preset.preset_id => {
                            Some(preset_place_of(entry))
                        }
                        _ => None,
                    });
            views.push(build_preset_view(
                &preset,
                running_place.is_some(),
                running_place,
            ));
        }
        Ok(views)
    }

    /// 读取单个分屏预设及其运行状态：按标识直接取存储记录，不再遍历整张列表。
    pub fn preset_view(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> anyhow::Result<PresetView> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let preset = {
            let store = lock_recover(&runtime.preset_store);
            store.get(preset_id).cloned()
        };
        let Some(preset) = preset else {
            return Err(CogxError::not_found("preset not found").into());
        };
        let running_place = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_capability(workspace_id, &HostCapability::Preset(preset_id.clone()))
                .map(|(_, entry)| preset_place_of(&entry))
        };
        Ok(build_preset_view(
            &preset,
            running_place.is_some(),
            running_place,
        ))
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
        let view = self.preset_view(workspace_id, &saved.preset_id)?;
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
        self.preset_view(workspace_id, preset_id)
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
            return self.preset_view(workspace_id, preset_id);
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
        // 工作区主窗未打开时先用磁盘数据探测；是否加载运行时与唤醒主窗由目标形态决定。
        let (probe_runtime, runtime_loaded) = match self.workspace_runtime(workspace_id) {
            Ok(runtime) => (runtime, true),
            Err(_) => (self.workspace_data_runtime(workspace_id)?, false),
        };
        let preset = {
            let store = lock_recover(&probe_runtime.preset_store);
            store.get(preset_id).cloned()
        };
        let Some(preset) = preset else {
            return Err(CogxError::not_found("preset not found").into());
        };
        let existing_place = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_capability(workspace_id, &HostCapability::Preset(preset_id.clone()))
                .map(|(_, entry)| preset_place_of(&entry))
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
                        return self.preset_view(workspace_id, preset_id);
                    }
                    PresetPlace::Embedded => {
                        if !runtime_loaded || !self.is_workspace_open(workspace_id) {
                            self.open_workspace(workspace_id)?;
                        }
                        self.request_window(WindowRequest::OpenWorkspace {
                            workspace_id: workspace_id.clone(),
                            name: self.workspace_display_name(workspace_id),
                        });
                        self.ensure_preset_tab(workspace_id, preset_id, &preset.name, true);
                        self.notify_preset_focus(workspace_id, preset_id);
                    }
                    PresetPlace::Window => {
                        if !runtime_loaded {
                            self.ensure_workspace_runtime_loaded(workspace_id)?;
                        }
                        self.request_window(WindowRequest::FocusPreset {
                            workspace_id: workspace_id.clone(),
                            preset_id: preset_id.clone(),
                        });
                    }
                }
                return self.preset_view(workspace_id, preset_id);
            }
            // 切换到另一承载形态：先关闭旧视口与槽位实例；从壁纸模式切走时清空原显示器槽位选择。
            if !runtime_loaded {
                self.ensure_workspace_runtime_loaded(workspace_id)?;
            }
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
                // Dock 模式需要工作区主窗承载预设，未启动时唤醒主窗并加载运行时。
                let _runtime = if !runtime_loaded || !self.is_workspace_open(workspace_id) {
                    self.open_workspace(workspace_id)?;
                    self.workspace_runtime(workspace_id)?
                } else {
                    probe_runtime
                };
                self.ensure_preset_embedded_capability(workspace_id, preset_id)?;
                self.request_window(WindowRequest::OpenWorkspace {
                    workspace_id: workspace_id.clone(),
                    name: self.workspace_display_name(workspace_id),
                });
                self.ensure_preset_tab(workspace_id, preset_id, &preset.name, true);
                self.notify_preset_focus(workspace_id, preset_id);
            }
            PluginMode::Solo | PluginMode::Wallpaper => {
                // Solo 模式只按需加载运行时，打开独立预设窗口，不唤醒工作区主窗。
                let _runtime = if runtime_loaded {
                    probe_runtime
                } else {
                    self.ensure_workspace_runtime_loaded(workspace_id)?
                };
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
        self.preset_view(workspace_id, preset_id)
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

// 由宿主能力条目判断预设当前承载位置：寄生在插件坞、独立窗或壁纸槽位。
fn preset_place_of(entry: &TokenIdentity) -> PresetPlace {
    if entry.embedded() {
        PresetPlace::Embedded
    } else if entry.display_id().is_some() {
        PresetPlace::Wallpaper
    } else {
        PresetPlace::Window
    }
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
