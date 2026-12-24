//! 程序坞配置管理：读取与保存 `dock.json`，拆出与收回独立 `dock.html` 窗口。

use std::sync::Arc;

use crate::contract::DockConfig;
use crate::contract::PresetId;
use crate::contract::WorkspaceId;

use crate::runtime::state::CoreRuntime;
use crate::runtime::window_request::WindowRequest;

impl CoreRuntime {
    /// 读取工作区程序坞配置。
    pub fn get_dock(&self, workspace_id: &WorkspaceId) -> anyhow::Result<DockConfig> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let store = runtime
            .dock_store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Ok(store.config().clone())
    }

    /// 保存程序坞配置：落盘后按 `detached` 切换独立 Dock 窗口并更新能力令牌形态。
    pub fn save_dock(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        next: DockConfig,
    ) -> anyhow::Result<DockConfig> {
        let runtime = self.workspace_runtime(workspace_id)?;
        let previous_detached = {
            let store = runtime
                .dock_store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.config().detached
        };
        let saved = {
            let mut store = runtime
                .dock_store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.save(next)?
        };
        if saved.detached {
            self.ensure_dock_window_token(workspace_id)?;
            if !previous_detached {
                self.request_window(WindowRequest::OpenDock {
                    workspace_id: workspace_id.clone(),
                });
            }
        } else {
            if previous_detached {
                self.request_window(WindowRequest::CloseDock {
                    workspace_id: workspace_id.clone(),
                });
            }
            self.ensure_dock_embedded_capability(workspace_id)?;
        }
        self.notify_dock_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "dock.manage",
            "SAVED",
            Some(format!("detached={}", saved.detached).as_str()),
        );
        Ok(saved)
    }

    /// 独立 Dock 窗口销毁后的收尾：能力令牌降回主窗寄生形态并把配置写回未拆出。
    pub fn handle_dock_window_destroyed(&self, workspace_id: &WorkspaceId) {
        if let Err(error) = self.ensure_dock_embedded_capability(workspace_id) {
            self.logger.log_system(
                "warn",
                Some(workspace_id),
                None,
                "dock.manage",
                "EMBED_FAILED",
                Some(error.to_string().as_str()),
            );
        }
        let Ok(runtime) = self.workspace_runtime(workspace_id) else {
            return;
        };
        let current = {
            let store = runtime
                .dock_store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.config().clone()
        };
        if current.detached {
            let mut next = current;
            next.detached = false;
            let save_result = {
                let mut store = runtime
                    .dock_store
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                store.save(next)
            };
            if let Err(error) = save_result {
                self.logger.log_system(
                    "warn",
                    Some(workspace_id),
                    None,
                    "workspace.dock",
                    "SAVE_FAILED",
                    Some(error.to_string().as_str()),
                );
            }
        }
        self.notify_dock_changed(workspace_id);
    }

    /// 独立分屏预设窗销毁后的收尾：撤销预设能力令牌、终止窗内插件、清理归属并广播刷新。
    pub fn handle_preset_window_destroyed(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
        window_label: &str,
    ) {
        self.revoke_preset_capability(workspace_id, preset_id);
        let terminated = self.terminate_instances_in_window(workspace_id, window_label);
        // 仍在运行的 Solo 槽插件（以及未随窗结束的实例）清除预设归属，避免聚焦已关闭预设。
        let affected: Vec<crate::contract::PluginId> = {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut items = Vec::new();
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
        if terminated > 0 {
            self.notify_plugins_changed(workspace_id);
        }
        self.notify_presets_changed(workspace_id);
        self.unload_workspace_if_idle(workspace_id);
    }
}
