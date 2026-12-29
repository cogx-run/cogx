//! 分屏预设槽位【在此处重新打开】：槽位归属解析、确认窗交互与按目标槽位重启。

use crate::CogxError;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginView;
use crate::contract::PresetId;
use crate::contract::WorkspaceId;
use tokio::sync::oneshot;

use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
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
}
