//! 工作区标签快照与标签操作：关闭时保存/清空、打开时恢复、内存排序与全部关闭。

use std::sync::Arc;

use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PresetId;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceTabKind;
use crate::contract::WorkspaceTabsResult;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use crate::runtime::workspace::WakeOptions;
use crate::runtime::workspace::WorkspaceRuntime;

impl CoreRuntime {
    /// 关闭主窗或工作区时按偏好保存标签快照；未开启保留标签则清空磁盘快照。
    pub(crate) fn save_or_clear_tab_snapshot(&self, workspace_id: &WorkspaceId) {
        let runtime = {
            let runtimes = self.workspace.runtimes();
            runtimes.get(workspace_id).cloned()
        };
        let Some(runtime) = runtime else {
            return;
        };
        self.ensure_initial_tabs(workspace_id, &runtime);
        let mut meta = crate::read_workspace_meta(&runtime.root);
        if meta.preferences.keep_tabs_on_close {
            let view = {
                let guard = lock_recover(&runtime.tabs);
                guard.view()
            };
            meta.tabs = view.items;
        } else {
            meta.tabs = Vec::new();
        }
        if let Err(error) = crate::write_workspace_meta(&runtime.root, &meta) {
            self.logger.log_system(
                "warn",
                Some(workspace_id),
                None,
                "workspace.tabs",
                "SAVE_FAILED",
                Some(error.to_string().as_str()),
            );
        }
    }

    /// 打开工作区后恢复上次关闭时的标签栏；未开启保留标签时清理磁盘中残留快照。
    pub(crate) fn restore_workspace_tabs(
        &self,
        workspace_id: &WorkspaceId,
        runtime: &Arc<WorkspaceRuntime>,
    ) {
        let mut meta = crate::read_workspace_meta(&runtime.root);
        if !meta.preferences.keep_tabs_on_close {
            if !meta.tabs.is_empty() {
                meta.tabs = Vec::new();
                if let Err(error) = crate::write_workspace_meta(&runtime.root, &meta) {
                    self.logger.log_system(
                        "warn",
                        Some(workspace_id),
                        None,
                        "workspace.tabs",
                        "CLEAR_FAILED",
                        Some(error.to_string().as_str()),
                    );
                }
            }
            self.reset_workspace_tabs(workspace_id, runtime);
            return;
        }
        let saved = meta.tabs.clone();
        if saved.is_empty() {
            self.reset_workspace_tabs(workspace_id, runtime);
            return;
        }
        {
            let mut guard = lock_recover(&runtime.tabs);
            guard.restore(saved.clone(), None);
        }
        let mut invalid: Vec<String> = Vec::new();
        for tab in &saved {
            match tab.kind {
                WorkspaceTabKind::Plugin => {
                    let Some(raw) = tab.plugin_id.as_deref() else {
                        invalid.push(tab.tab_id.clone());
                        continue;
                    };
                    let Ok(plugin_id) = PluginId::parse(raw) else {
                        invalid.push(tab.tab_id.clone());
                        continue;
                    };
                    let options = WakeOptions {
                        force_mode: Some(PluginMode::Dock),
                        notify_failure: false,
                        focus_when_running: false,
                        ..WakeOptions::default()
                    };
                    if self
                        .open_plugin_internal(workspace_id, &plugin_id, options)
                        .is_err()
                    {
                        invalid.push(tab.tab_id.clone());
                    }
                }
                WorkspaceTabKind::Preset => {
                    let Some(raw) = tab.preset_id.as_deref() else {
                        invalid.push(tab.tab_id.clone());
                        continue;
                    };
                    let Ok(preset_id) = PresetId::parse(raw) else {
                        invalid.push(tab.tab_id.clone());
                        continue;
                    };
                    if self.open_preset(workspace_id, &preset_id).is_err() {
                        invalid.push(tab.tab_id.clone());
                    }
                }
                WorkspaceTabKind::File => {
                    let exists = tab
                        .path
                        .as_deref()
                        .map(|path| runtime.root.join(path).is_file())
                        .unwrap_or(false);
                    if !exists {
                        invalid.push(tab.tab_id.clone());
                    }
                }
            }
        }
        let view = {
            let mut guard = lock_recover(&runtime.tabs);
            for tab_id in &invalid {
                guard.close(tab_id);
            }
            let mut order: Vec<String> = Vec::new();
            for tab in &saved {
                if !invalid.contains(&tab.tab_id) {
                    order.push(tab.tab_id.clone());
                }
            }
            guard.reorder(&order);
            if let Some(first) = order.first() {
                guard.set_active(first);
            }
            guard.view()
        };
        self.broadcast_workspace_tabs(workspace_id, &view);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.tabs",
            "RESTORED",
            Some(format!("count={}", view.items.len()).as_str()),
        );
    }

    // 清空内存标签并推送，避免重开主窗时沿用上一次的陈旧标签。
    fn reset_workspace_tabs(&self, workspace_id: &WorkspaceId, runtime: &Arc<WorkspaceRuntime>) {
        let view = {
            let mut guard = lock_recover(&runtime.tabs);
            guard.restore(Vec::new(), None);
            guard.view()
        };
        self.broadcast_workspace_tabs(workspace_id, &view);
    }

    /// 调整工作区标签页顺序：仅更新内存状态并推送，不落盘。
    pub fn workspace_tabs_reorder(
        &self,
        workspace_id: &WorkspaceId,
        tab_ids: &[String],
    ) -> anyhow::Result<WorkspaceTabsResult> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let view = {
            let mut guard = lock_recover(&runtime.tabs);
            guard.reorder(tab_ids);
            guard.view()
        };
        self.broadcast_workspace_tabs(workspace_id, &view);
        Ok(view)
    }

    /// 关闭工作区全部标签页：插件标签结束实例、预设标签关闭预设、文件标签直接移除。
    pub fn workspace_tabs_close_all(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<WorkspaceTabsResult> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let removed = {
            let mut guard = lock_recover(&runtime.tabs);
            guard.close_all()
        };
        let mut terminated_plugin = false;
        for tab in removed {
            match tab.kind {
                WorkspaceTabKind::File => {}
                WorkspaceTabKind::Plugin => {
                    if let Some(raw) = tab.plugin_id.as_deref()
                        && let Ok(plugin_id) = PluginId::parse(raw)
                    {
                        self.terminate_plugin_instance(workspace_id, &plugin_id);
                        terminated_plugin = true;
                    }
                }
                WorkspaceTabKind::Preset => {
                    if let Some(raw) = tab.preset_id.as_deref()
                        && let Ok(preset_id) = PresetId::parse(raw)
                    {
                        let _ = self.close_preset(workspace_id, &preset_id);
                    }
                }
            }
        }
        if terminated_plugin {
            self.notify_plugins_changed(workspace_id);
        }
        let view = {
            let guard = lock_recover(&runtime.tabs);
            guard.view()
        };
        self.broadcast_workspace_tabs(workspace_id, &view);
        Ok(view)
    }
}
