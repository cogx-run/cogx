//! 壁纸目标校验、启动与停止：普通插件与分屏预设的壁纸窗口生命周期实现。

use crate::CogxError;
use crate::contract::HOST_EVENT_WORKSPACES_CHANGED;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PresetId;
use crate::contract::WorkspaceId;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use crate::runtime::window_request::WallpaperWindowTarget;
use crate::runtime::window_request::WindowRequest;
use crate::runtime::workspace::WakeOptions;
use serde_json::json;

use super::ResolvedTarget;
use super::WallpaperSlotTarget;
use super::WallpaperTargetKind;

impl CoreRuntime {
    // 校验槽位目标：工作区存在、插件/预设存在且可运行；返回解析后的目标信息。
    pub(super) fn validate_wallpaper_target(
        &self,
        target: &WallpaperSlotTarget,
    ) -> anyhow::Result<ResolvedTarget> {
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(&target.workspace_id)?.clone()
        };
        match target.kind {
            WallpaperTargetKind::Plugin => {
                let plugin_id = PluginId::parse(&target.target_id).map_err(|error| {
                    CogxError::invalid_argument(format!("invalid plugin id: {error}"))
                })?;
                let runtime = self.workspace_data_runtime(&target.workspace_id)?;
                let runnable =
                    self.inspect_runnable_plugin(&runtime, &target.workspace_id, &plugin_id)?;
                if runnable.is_weblet {
                    return Err(CogxError::new(
                        crate::contract::ErrorCode::NotSupported,
                        "weblet plugin cannot run as wallpaper",
                    )
                    .into());
                }
                let _ = record;
                Ok(ResolvedTarget::Plugin {
                    workspace_id: target.workspace_id.clone(),
                    plugin_id,
                })
            }
            WallpaperTargetKind::Preset => {
                let preset_id = PresetId::parse(&target.target_id).map_err(|error| {
                    CogxError::invalid_argument(format!("invalid preset id: {error}"))
                })?;
                let runtime = self.workspace_data_runtime(&target.workspace_id)?;
                let preset = {
                    let store = lock_recover(&runtime.preset_store);
                    store.get(&preset_id).cloned()
                };
                let Some(preset) = preset else {
                    return Err(CogxError::not_found("preset not found").into());
                };
                Ok(ResolvedTarget::Preset {
                    workspace_id: target.workspace_id.clone(),
                    preset_id,
                    title: preset.name,
                })
            }
        }
    }

    // 启动已校验目标到指定显示器；cursor 为 Some 时推进轮转游标。
    pub(super) fn start_wallpaper_resolved(
        &self,
        resolved: ResolvedTarget,
        display_id: &str,
        cursor: Option<u32>,
    ) -> anyhow::Result<()> {
        let target = resolved.slot_target();
        // 同一目标已在别的显示器运行或当前显示器运行其它目标：先停止旧实例。
        let same_target_displays =
            self.displays_matching_target(&target.workspace_id, target.kind, &target.target_id);
        for other_display in &same_target_displays {
            if other_display == display_id {
                continue;
            }
            if self.wallpaper_running_on_display(other_display) {
                self.stop_wallpaper_on_display(other_display, true, false, "REPLACED")?;
            }
        }
        let replaced_same_display = self.wallpaper_running_on_display(display_id);
        if replaced_same_display {
            let current = self.wallpaper_target_on_display(display_id);
            if current.as_ref() != Some(&target) {
                // 同显示器替换目标时不关闭窗口，交给窗口层复用并导航。
                self.stop_wallpaper_on_display(display_id, false, false, "REPLACED")?;
            }
        }
        match &resolved {
            ResolvedTarget::Plugin {
                workspace_id,
                plugin_id,
            } => {
                self.start_plugin_wallpaper(workspace_id, plugin_id, display_id)?;
            }
            ResolvedTarget::Preset {
                workspace_id,
                preset_id,
                title,
            } => {
                self.start_preset_wallpaper(workspace_id, preset_id, title.as_str(), display_id)?;
            }
        }
        {
            let mut store = lock_recover(&self.wallpaper_slots);
            store.assign_slot(display_id, target.clone(), cursor)?;
        }
        let kind_text = match target.kind {
            WallpaperTargetKind::Plugin => "plugin",
            WallpaperTargetKind::Preset => "preset",
        };
        // 日志的插件列只在目标是插件时填写；预设壁纸用 detail 里的 target 标识区分。
        let plugin_for_log = match &resolved {
            ResolvedTarget::Plugin { plugin_id, .. } => Some(plugin_id.clone()),
            ResolvedTarget::Preset { .. } => None,
        };
        self.logger.log_system(
            "info",
            Some(&target.workspace_id),
            plugin_for_log.as_ref(),
            "wallpaper.lifecycle",
            "STARTED",
            Some(
                format!(
                    "display={display_id} kind={kind_text} target={}",
                    target.target_id
                )
                .as_str(),
            ),
        );
        self.broadcast_host_event(
            HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": target.workspace_id.as_str() }),
        );
        Ok(())
    }

    // 启动插件壁纸实例：若插件当前处于 Dock/Solo 先结束旧实例，再按壁纸模式启动唯一实例。
    fn start_plugin_wallpaper(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        display_id: &str,
    ) -> anyhow::Result<()> {
        let existing_mode = {
            let tokens = lock_recover(&self.tokens);
            tokens
                .find_plugin(workspace_id, plugin_id)
                .and_then(|(_, entry)| entry.plugin_mode())
        };
        if existing_mode == Some(PluginMode::Wallpaper) {
            let already_here = self.wallpaper_display_for_target(&WallpaperSlotTarget {
                workspace_id: workspace_id.clone(),
                kind: WallpaperTargetKind::Plugin,
                target_id: plugin_id.as_str().to_string(),
            });
            if already_here.as_deref() == Some(display_id) {
                return Ok(());
            }
        }
        if existing_mode.is_some() {
            self.terminate_plugin_instance(workspace_id, plugin_id);
        }
        let options = WakeOptions {
            force_mode: Some(PluginMode::Wallpaper),
            window_label_override: None,
            preset_id: None,
            notify_failure: true,
            focus_when_running: false,
            wallpaper_display_id: Some(display_id.to_string()),
            preserve_presentation: false,
        };
        let _ = self.open_plugin_internal(workspace_id, plugin_id, options)?;
        Ok(())
    }

    // 启动分屏预设壁纸：关闭旧预设视口，建立壁纸能力令牌并启动面板槽位插件。
    fn start_preset_wallpaper(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
        title: &str,
        display_id: &str,
    ) -> anyhow::Result<()> {
        let runtime = self.ensure_workspace_runtime_loaded(workspace_id)?;
        let preset = {
            let store = lock_recover(&runtime.preset_store);
            store.get(preset_id).cloned()
        };
        let Some(preset) = preset else {
            return Err(CogxError::not_found("preset not found").into());
        };
        // 同一预设已在其它位置运行：先关闭旧视口与槽位实例。
        let already_here = self
            .preset_wallpaper_display(workspace_id, preset_id)
            .as_deref()
            == Some(display_id);
        if already_here {
            return Ok(());
        }
        if self.preset_is_open_anywhere(workspace_id, preset_id) {
            let _ = self.close_preset(workspace_id, preset_id);
        }
        self.ensure_preset_wallpaper_capability(workspace_id, preset_id, display_id)?;
        self.request_window(WindowRequest::OpenWallpaper {
            workspace_id: workspace_id.clone(),
            display_id: display_id.to_string(),
            title: title.to_string(),
            target: WallpaperWindowTarget::Preset {
                preset_id: preset_id.clone(),
            },
        });
        let items = crate::runtime::workspace::preset_batch_items(&preset, false);
        self.start_plugins_batch(workspace_id, items);
        self.notify_presets_changed(workspace_id);
        Ok(())
    }

    // 停止预设壁纸：撤销能力令牌、终止槽位插件并可选关闭窗口。
    pub(super) fn stop_preset_wallpaper_instance(
        &self,
        workspace_id: &WorkspaceId,
        display_id: &str,
        window_label: &str,
        close_window: bool,
    ) {
        let capability = {
            let tokens = lock_recover(&self.tokens);
            tokens.find_preset_wallpaper_by_display(display_id)
        };
        let Some((_, entry)) = capability else {
            return;
        };
        let Some(crate::identity::HostCapability::Preset(preset_id)) = entry.capability().cloned()
        else {
            return;
        };
        self.revoke_preset_capability(workspace_id, &preset_id);
        let affected = self.preset_plugin_ids(workspace_id, &preset_id);
        for plugin_id in affected {
            self.terminate_plugin_instance(workspace_id, &plugin_id);
        }
        self.remove_preset_tab(workspace_id, &preset_id);
        self.notify_presets_changed(workspace_id);
        if close_window && !window_label.is_empty() {
            self.request_window(WindowRequest::CloseWallpaper {
                window_label: window_label.to_string(),
            });
        }
        let _ = self.with_wallpaper_slots(|store| store.set_running(display_id, false));
    }

    // 查找占用指定显示器壁纸窗口的预设工作区与标识。
    pub(super) fn preset_wallpaper_workspace(
        &self,
        display_id: &str,
        window_label: &str,
    ) -> Option<WorkspaceId> {
        let tokens = lock_recover(&self.tokens);
        tokens
            .find_preset_wallpaper_by_display(display_id)
            .filter(|(_, entry)| entry.window_label() == Some(window_label))
            .and_then(|(_, entry)| entry.workspace_id().cloned())
    }

    // 当前运行中的壁纸显示器集合（插件壁纸 + 预设壁纸）。
    pub(super) fn running_wallpaper_displays(&self) -> Vec<String> {
        let mut displays: Vec<String> = Vec::new();
        let tokens = lock_recover(&self.tokens);
        for entry in tokens.wallpaper_instances() {
            if let Some(display_id) = entry.display_id() {
                displays.push(display_id.to_string());
            }
        }
        for entry in tokens.all_entries() {
            if entry.is_capability()
                && let Some(display_id) = entry.display_id()
                && !displays.iter().any(|item| item == display_id)
            {
                displays.push(display_id.to_string());
            }
        }
        displays
    }

    // 指定显示器当前是否有壁纸实例运行。
    pub(super) fn wallpaper_running_on_display(&self, display_id: &str) -> bool {
        let tokens = lock_recover(&self.tokens);
        tokens.find_wallpaper_by_display(display_id).is_some()
            || tokens
                .find_preset_wallpaper_by_display(display_id)
                .is_some()
    }

    // 指定显示器当前运行壁纸的槽位目标（仅插件/预设；无运行返回 None）。
    pub(super) fn wallpaper_target_on_display(
        &self,
        display_id: &str,
    ) -> Option<WallpaperSlotTarget> {
        let tokens = lock_recover(&self.tokens);
        if let Some((_, entry)) = tokens.find_wallpaper_by_display(display_id) {
            return Some(WallpaperSlotTarget {
                workspace_id: entry.workspace_id()?.clone(),
                kind: WallpaperTargetKind::Plugin,
                target_id: entry.plugin_id()?.as_str().to_string(),
            });
        }
        if let Some((_, entry)) = tokens.find_preset_wallpaper_by_display(display_id)
            && let Some(crate::identity::HostCapability::Preset(preset_id)) = entry.capability()
        {
            return Some(WallpaperSlotTarget {
                workspace_id: entry.workspace_id()?.clone(),
                kind: WallpaperTargetKind::Preset,
                target_id: preset_id.as_str().to_string(),
            });
        }
        None
    }

    // 在令牌表里查找目标当前以壁纸模式运行的显示器。
    pub(super) fn wallpaper_display_for_target(
        &self,
        target: &WallpaperSlotTarget,
    ) -> Option<String> {
        let tokens = lock_recover(&self.tokens);
        match target.kind {
            WallpaperTargetKind::Plugin => {
                let plugin_id = PluginId::parse(&target.target_id).ok()?;
                tokens
                    .find_plugin(&target.workspace_id, &plugin_id)
                    .and_then(|(_, entry)| {
                        if entry.plugin_mode() == Some(PluginMode::Wallpaper) {
                            entry.display_id().map(str::to_string)
                        } else {
                            None
                        }
                    })
            }
            WallpaperTargetKind::Preset => {
                let preset_id = PresetId::parse(&target.target_id).ok()?;
                tokens
                    .find_preset_wallpaper(&target.workspace_id, &preset_id)
                    .and_then(|(_, entry)| entry.display_id().map(str::to_string))
            }
        }
    }

    // 查找槽位配置里匹配目标的所有显示器标识。
    pub(super) fn displays_matching_target(
        &self,
        workspace_id: &WorkspaceId,
        kind: WallpaperTargetKind,
        target_id: &str,
    ) -> Vec<String> {
        let store = lock_recover(&self.wallpaper_slots);
        let mut displays: Vec<String> = Vec::new();
        for slot in store.slots() {
            if let Some(target) = &slot.target
                && target.workspace_id == *workspace_id
                && target.kind == kind
                && target.target_id == target_id
            {
                displays.push(slot.display_id.clone());
            }
        }
        displays
    }

    // 预设是否已在任意位置（嵌入/独立窗/壁纸）打开。
    fn preset_is_open_anywhere(&self, workspace_id: &WorkspaceId, preset_id: &PresetId) -> bool {
        let tokens = lock_recover(&self.tokens);
        tokens
            .find_capability(
                workspace_id,
                &crate::identity::HostCapability::Preset(preset_id.clone()),
            )
            .is_some()
    }

    // 查找预设壁纸当前所在显示器。
    fn preset_wallpaper_display(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> Option<String> {
        let tokens = lock_recover(&self.tokens);
        tokens
            .find_preset_wallpaper(workspace_id, preset_id)
            .and_then(|(_, entry)| entry.display_id().map(str::to_string))
    }

    // 读取槽位中目标显示标题：插件取扫描标题，预设取预设名称。
    pub(super) fn resolve_target_title(&self, target: &WallpaperSlotTarget) -> Option<String> {
        match target.kind {
            WallpaperTargetKind::Plugin => {
                let plugin_id = PluginId::parse(&target.target_id).ok()?;
                let runtime = self.workspace_data_runtime(&target.workspace_id).ok()?;
                if let Some(scanned) = runtime.scanned_plugin(&plugin_id) {
                    return Some(scanned.meta.title.clone());
                }
                Some(plugin_id.plugin_name().ok()?.as_str().to_string())
            }
            WallpaperTargetKind::Preset => {
                let preset_id = PresetId::parse(&target.target_id).ok()?;
                let runtime = self.workspace_data_runtime(&target.workspace_id).ok()?;
                let store = lock_recover(&runtime.preset_store);
                store.get(&preset_id).map(|preset| preset.name.clone())
            }
        }
    }

    // 终止壁纸插件实例后清理其可能出现的工作区标签（安全兜底）。
    pub(super) fn clear_plugin_tab_for_wallpaper(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) {
        self.remove_plugin_tab(workspace_id, plugin_id);
    }

    // 访问全局壁纸槽位存储的便捷封装。
    pub(crate) fn with_wallpaper_slots<R>(
        &self,
        f: impl FnOnce(&mut crate::WallpaperSlotsStore) -> R,
    ) -> R {
        let mut guard = lock_recover(&self.wallpaper_slots);
        f(&mut guard)
    }
}
