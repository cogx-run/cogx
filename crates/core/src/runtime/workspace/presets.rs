//! 分屏预设管理：列表、保存、删除、打开、占位槽位确认重启与批量启动。

use std::sync::Arc;

use crate::CogxError;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginView;
use crate::contract::Preset;
use crate::contract::PresetId;
use crate::contract::PresetInput;
use crate::contract::PresetPlace;
use crate::contract::PresetView;
use crate::contract::WorkspaceId;
use crate::identity::HostCapability;
use tokio::sync::oneshot;

use super::plugins::WakeOptions;
use crate::runtime::state::BatchItem;
use crate::runtime::state::CoreRuntime;
use crate::runtime::state::WakePlacement;
use crate::runtime::state::notify::PendingConfirm;
use crate::runtime::window_request::WindowRequest;

impl CoreRuntime {
    /// 列出工作区分屏预设及其运行状态。
    pub fn list_presets(&self, workspace_id: &WorkspaceId) -> anyhow::Result<Vec<PresetView>> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let presets: Vec<Preset> = {
            let store = runtime
                .preset_store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.presets().to_vec()
        };
        let capabilities = {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        let runtime = self.workspace_runtime(workspace_id)?;
        runtime.rescan()?;
        let scanned = runtime.scanned_snapshot();
        crate::preset::validate_weblet_slot_placement(&input, |plugin_id| {
            scanned
                .get(plugin_id)
                .map(|plugin| plugin.meta.weblet.is_some())
                .unwrap_or(false)
        })?;
        let saved = {
            let mut store = runtime
                .preset_store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> anyhow::Result<bool> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let removed = {
            let mut store = runtime
                .preset_store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.delete(preset_id)?
        };
        if !removed {
            return Ok(false);
        }
        let capability = {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            tokens.find_capability(workspace_id, &HostCapability::Preset(preset_id.clone()))
        };
        if let Some((_, entry)) = capability
            && !entry.embedded()
        {
            self.request_window(WindowRequest::ClosePresets {
                workspace_id: workspace_id.clone(),
                preset_id: preset_id.clone(),
            });
        }
        self.revoke_preset_capability(workspace_id, preset_id);
        let affected: Vec<PluginId> = {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        };
        for plugin_id in affected {
            let token = {
                let tokens = self
                    .tokens
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                tokens
                    .find_plugin(workspace_id, &plugin_id)
                    .map(|(token, _)| token)
            };
            if let Some(token) = token {
                let mut tokens = self
                    .tokens
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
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

    /// 打开分屏预设：未打开时建立承载位置并批量启动槽位，已打开时聚焦现有视口。
    pub fn open_preset(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
    ) -> anyhow::Result<PresetView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let preset = {
            let store = runtime
                .preset_store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.get(preset_id).cloned()
        };
        let Some(preset) = preset else {
            return Err(CogxError::not_found("preset not found").into());
        };
        let existing_place = {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            tokens
                .find_capability(workspace_id, &HostCapability::Preset(preset_id.clone()))
                .map(|(_, entry)| {
                    if entry.embedded() {
                        PresetPlace::Embedded
                    } else {
                        PresetPlace::Window
                    }
                })
        };
        if let Some(place) = existing_place {
            match place {
                PresetPlace::Embedded => {
                    self.request_window(WindowRequest::OpenWorkspace {
                        workspace_id: workspace_id.clone(),
                        name: self.workspace_display_name(workspace_id),
                    });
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
        match preset.mode {
            PluginMode::Dock => {
                self.ensure_preset_embedded_capability(workspace_id, preset_id)?;
                self.request_window(WindowRequest::OpenWorkspace {
                    workspace_id: workspace_id.clone(),
                    name: self.workspace_display_name(workspace_id),
                });
                self.notify_preset_focus(workspace_id, preset_id);
            }
            PluginMode::Solo => {
                self.ensure_preset_window_token(workspace_id, preset_id)?;
                self.request_window(WindowRequest::OpenPresets {
                    workspace_id: workspace_id.clone(),
                    preset_id: preset_id.clone(),
                    title: preset.name.clone(),
                });
            }
        }
        // 槽位启动顺序：普通槽从左到右从上到下，再 Solo 槽按数组顺序。
        let mut items: Vec<BatchItem> = Vec::new();
        for slot in &preset.panel_slots {
            let Some(plugin_id) = slot else {
                continue;
            };
            items.push(BatchItem {
                plugin_id: plugin_id.clone(),
                placement: WakePlacement::PresetPanel {
                    preset_id: preset_id.clone(),
                },
            });
        }
        for plugin_id in &preset.solo_slots {
            items.push(BatchItem {
                plugin_id: plugin_id.clone(),
                placement: WakePlacement::PresetSolo {
                    preset_id: preset_id.clone(),
                },
            });
        }
        self.notify_presets_changed(workspace_id);
        self.enqueue_batch(workspace_id, items);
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

    /// 分屏槽位占位页【在此处重新打开】：已在别处运行时弹确认，确认后保留令牌重启。
    pub async fn reopen_preset_slot(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
        plugin_id: &PluginId,
    ) -> anyhow::Result<PluginView> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let preset = {
            let store = runtime
                .preset_store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.get(preset_id).cloned()
        };
        let Some(preset) = preset else {
            return Err(CogxError::not_found("preset not found").into());
        };
        let placement = if preset
            .panel_slots
            .iter()
            .any(|slot| slot.as_ref() == Some(plugin_id))
        {
            WakePlacement::PresetPanel {
                preset_id: preset_id.clone(),
            }
        } else if preset.solo_slots.iter().any(|item| item == plugin_id) {
            WakePlacement::PresetSolo {
                preset_id: preset_id.clone(),
            }
        } else {
            return Err(CogxError::invalid_argument("plugin is not in this preset").into());
        };
        let capability = {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            tokens.find_capability(workspace_id, &HostCapability::Preset(preset_id.clone()))
        };
        let Some((_, cap_entry)) = capability else {
            return Err(CogxError::not_found("preset is not open").into());
        };
        let options = match &placement {
            WakePlacement::PresetPanel { .. } => {
                let label = if cap_entry.embedded() {
                    crate::address::workspace_label(workspace_id)
                } else {
                    crate::address::preset_window_label(workspace_id, preset_id)
                };
                WakeOptions {
                    force_mode: Some(PluginMode::Dock),
                    window_label_override: Some(label),
                    preset_id: Some(preset_id.clone()),
                    notify_failure: true,
                    focus_when_running: false,
                }
            }
            WakePlacement::PresetSolo { .. } => WakeOptions {
                force_mode: Some(PluginMode::Solo),
                window_label_override: None,
                preset_id: Some(preset_id.clone()),
                notify_failure: true,
                focus_when_running: false,
            },
            WakePlacement::Default => WakeOptions::default(),
        };
        let existing = {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            tokens.find_plugin(workspace_id, plugin_id)
        };
        let Some((_, entry)) = existing else {
            return self.open_plugin_internal(workspace_id, plugin_id, options);
        };
        if entry.preset_id() == Some(preset_id) {
            return self.build_plugin_view_for(&runtime, workspace_id, plugin_id);
        }
        let confirmed = self.confirm_host_reopen(workspace_id, plugin_id).await;
        if !confirmed {
            return self.build_plugin_view_for(&runtime, workspace_id, plugin_id);
        }
        self.restart_plugin_with_options(workspace_id, plugin_id, options)
    }

    // 弹宿主确认窗询问是否重启；无窗口层时直接同意。
    async fn confirm_host_reopen(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) -> bool {
        if !self.has_window_layer() {
            return true;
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
        let source_label = format!(
            "{} · {}",
            self.workspace_display_name(workspace_id),
            plugin_id.as_str()
        );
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
        receiver.await.unwrap_or(false)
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
