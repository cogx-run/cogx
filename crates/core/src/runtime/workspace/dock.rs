//! 程序坞配置管理：读取与保存 `dock.json`，拆出与收回独立 `dock.html` 窗口。

use crate::contract::DockConfig;
use crate::contract::PresetId;
use crate::contract::WorkspaceId;
use crate::identity::HostCapability;

use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use crate::runtime::window_request::WindowRequest;

impl CoreRuntime {
    /// 读取工作区程序坞配置。
    pub fn get_dock(&self, workspace_id: &WorkspaceId) -> anyhow::Result<DockConfig> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let store = lock_recover(&runtime.dock_store);
        Ok(store.config().clone())
    }

    /// 保存程序坞配置：落盘后按 `detached` 切换独立 Dock 窗口并更新能力令牌形态。
    ///
    /// 拆成独立窗口不会唤醒工作区主窗，只按需加载工作区运行时；
    /// 停靠到工作区侧边栏会关闭独立窗并唤醒或聚焦工作区主窗。
    pub fn save_dock(
        &self,
        workspace_id: &WorkspaceId,
        next: DockConfig,
    ) -> anyhow::Result<DockConfig> {
        let runtime = self.workspace_data_runtime(workspace_id)?;
        let previous = {
            let store = lock_recover(&runtime.dock_store);
            store.config().clone()
        };
        let saved = {
            let mut store = lock_recover(&runtime.dock_store);
            store.save(next)?
        };
        let appearance_changed =
            previous.titlebar != saved.titlebar || previous.transparent != saved.transparent;
        if saved.detached {
            // 独立窗口需要工作区运行时提供插件与预设数据；只加载运行时并延迟主窗，不唤醒主窗。
            if !self.has_workspace_runtime(workspace_id) {
                self.ensure_workspace_runtime_loaded(workspace_id)?;
            }
            self.ensure_dock_window_token(workspace_id)?;
            if !previous.detached {
                self.request_window(WindowRequest::OpenDock {
                    workspace_id: workspace_id.clone(),
                });
            } else if appearance_changed {
                self.request_window(WindowRequest::ApplyDockAppearance {
                    workspace_id: workspace_id.clone(),
                    titlebar: saved.titlebar,
                    transparent: saved.transparent,
                });
            }
        } else if previous.detached {
            // 停靠到侧边栏：切回内嵌能力令牌、关闭独立窗并唤醒或聚焦工作区主窗。
            // 主窗打开阶段由 Core 标记 Opening，独立坞销毁回调不会在中途卸载工作区运行时。
            self.ensure_dock_embedded_capability(workspace_id)?;
            self.request_window(WindowRequest::CloseDock {
                workspace_id: workspace_id.clone(),
            });
            self.open_workspace(workspace_id)?;
        } else if self.is_workspace_open(workspace_id) {
            // 已停靠且主窗已打开：只保存配置，不改窗口与能力令牌。
            self.ensure_dock_embedded_capability(workspace_id)?;
        }
        self.notify_dock_changed(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "dock.manage",
            "SAVED",
            Some(
                format!(
                    "detached={} titlebar={} transparent={}",
                    saved.detached, saved.titlebar, saved.transparent
                )
                .as_str(),
            ),
        );
        Ok(saved)
    }

    /// 独立 Dock 窗口销毁后的收尾：先把配置写回未拆出，再把能力令牌降回主窗寄生形态。
    pub fn handle_dock_window_destroyed(&self, workspace_id: &WorkspaceId) {
        if let Ok(runtime) = self.workspace_runtime(workspace_id) {
            let current = {
                let store = lock_recover(&runtime.dock_store);
                store.config().clone()
            };
            if current.detached {
                let mut next = current;
                next.detached = false;
                let save_result = {
                    let mut store = lock_recover(&runtime.dock_store);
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
        }
        // 状态落盘后再切换能力令牌，令牌始终最后回收。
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
        self.notify_dock_changed(workspace_id);
        self.unload_workspace_if_idle(workspace_id);
    }

    /// 独立分屏预设窗销毁后的收尾：仅当当前预设能力仍由该窗口承载时清理窗内实例与归属。
    ///
    /// 返回 true 表示本次销毁确实属于当前承载窗口；切换形态或重新打开后旧窗销毁返回 false，
    /// 避免误撤销新能力、误清插件归属或误终止新实例。
    pub fn handle_preset_window_destroyed(
        &self,
        workspace_id: &WorkspaceId,
        preset_id: &PresetId,
        window_label: &str,
    ) -> bool {
        let owned = {
            let tokens = lock_recover(&self.tokens);
            match tokens.find_capability(workspace_id, &HostCapability::Preset(preset_id.clone())) {
                Some((_, entry)) => {
                    !entry.embedded()
                        && entry.display_id().is_none()
                        && entry.window_label() == Some(window_label)
                }
                None => false,
            }
        };
        if !owned {
            return false;
        }
        let terminated = self.terminate_instances_in_window(workspace_id, window_label);
        // 仍在运行的 Solo 槽插件（以及未随窗结束的实例）清除预设归属，避免聚焦已关闭预设。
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
        if terminated > 0 {
            self.notify_plugins_changed(workspace_id);
        }
        self.notify_presets_changed(workspace_id);
        self.revoke_preset_capability(workspace_id, preset_id);
        self.unload_workspace_if_idle(workspace_id);
        true
    }
}
