//! 工作区打开/关闭：加载与卸载运行时、随工作区启动、空闲自动关闭与按窗口终止实例。

use crate::CogxError;
use crate::contract::PluginMode;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceView;
use crate::identity::HostCapability;
use crate::runtime::state::BatchItem;
use crate::runtime::state::CoreRuntime;
use crate::runtime::state::WakePlacement;
use crate::runtime::window_request::WindowRequest;
use crate::runtime::workspace::WorkspaceRuntime;
use serde_json::json;
use std::sync::Arc;

impl CoreRuntime {
    /// 打开工作区：校验并刷新登记信息、加载运行时、自动打开随工作区启用的插件。
    ///
    /// 已打开时只重新请求窗口层聚焦，不重复加载。
    pub fn open_workspace(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<WorkspaceView> {
        let existing = {
            let workspaces = self.workspace.runtimes();
            workspaces.get(workspace_id).cloned()
        };
        if let Some(runtime) = existing {
            // 已打开的工作区再次请求打开时刷新最后使用时间，供“恢复上次工作区”使用。
            let touch_result = {
                let mut registry = self.workspace.registry();
                registry.touch_opened(workspace_id)
            };
            if let Err(error) = touch_result {
                self.logger.log_system(
                    "warn",
                    Some(workspace_id),
                    None,
                    "workspace.registry",
                    "TOUCH_FAILED",
                    Some(error.to_string().as_str()),
                );
            }
            self.request_window(WindowRequest::OpenWorkspace {
                workspace_id: workspace_id.clone(),
                name: self.workspace_display_name(workspace_id),
            });
            self.broadcast_host_event(
                "workspaces-changed",
                json!({ "workspace_id": workspace_id.as_str() }),
            );
            return Ok(self.workspace_view(&runtime.record, true));
        }

        let (record, layout_rebuilt) = {
            let mut registry = self.workspace.registry();
            let outcome = registry.open(workspace_id.as_str())?;
            (outcome.record, outcome.layout_rebuilt)
        };
        if layout_rebuilt {
            self.logger.log_system(
                "warn",
                Some(&record.workspace_id),
                None,
                "workspace.layout",
                "REBUILT",
                Some("workspace .cogx layout was missing and has been rebuilt"),
            );
        }
        let runtime = WorkspaceRuntime::load(
            record.clone(),
            Arc::clone(&self.mount_sources),
            self.built_in_root.clone(),
        )?;
        let store_warning = {
            let store = runtime
                .store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.load_warning().map(|value| value.to_string())
        };
        if let Some(warning) = store_warning {
            self.logger.log_system(
                "warn",
                Some(&record.workspace_id),
                None,
                "workspace.plugins",
                "LOAD_WARNING",
                Some(warning.as_str()),
            );
        }
        if let Some(warning) = runtime.trash.load_warning() {
            self.logger.log_system(
                "warn",
                Some(&record.workspace_id),
                None,
                "workspace.trash",
                "LOAD_WARNING",
                Some(warning.as_str()),
            );
        }
        if let Some(warning) = runtime.preset_load_warning() {
            self.logger.log_system(
                "warn",
                Some(&record.workspace_id),
                None,
                "workspace.presets",
                "LOAD_WARNING",
                Some(warning.as_str()),
            );
        }
        if let Some(warning) = runtime.dock_load_warning() {
            self.logger.log_system(
                "warn",
                Some(&record.workspace_id),
                None,
                "workspace.dock",
                "LOAD_WARNING",
                Some(warning.as_str()),
            );
        }
        {
            let mut workspaces = self.workspace.runtimes_mut();
            workspaces.insert(workspace_id.clone(), Arc::clone(&runtime));
        }
        self.request_window(WindowRequest::OpenWorkspace {
            workspace_id: workspace_id.clone(),
            name: record.name.clone(),
        });
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.broadcast_host_event(
            "plugins-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.lifecycle",
            "OPENED",
            Some(format!("name={}", record.name).as_str()),
        );

        // 程序坞能力令牌：默认寄生于主窗；配置为 detached 时改为独立 dock.html 窗口形态。
        let dock_config = {
            let store = runtime
                .dock_store
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            store.config().clone()
        };
        if dock_config.detached {
            if let Err(error) = self.ensure_dock_window_token(workspace_id) {
                self.logger.log_system(
                    "warn",
                    Some(workspace_id),
                    None,
                    "workspace.dock",
                    "TOKEN_FAILED",
                    Some(error.to_string().as_str()),
                );
            }
            self.request_window(WindowRequest::OpenDock {
                workspace_id: workspace_id.clone(),
            });
        } else if let Err(error) = self.ensure_dock_embedded_capability(workspace_id) {
            self.logger.log_system(
                "warn",
                Some(workspace_id),
                None,
                "workspace.dock",
                "TOKEN_FAILED",
                Some(error.to_string().as_str()),
            );
        }

        // 随工作区启用的插件进入批量启动队列：等上一个 window.cogx ready 后再启动下一个。
        let entries = runtime.entries_snapshot();
        let mut items: Vec<BatchItem> = Vec::new();
        for entry in entries {
            if !entry.enabled || !entry.open_with_workspace {
                continue;
            }
            items.push(BatchItem {
                plugin_id: entry.plugin_id(),
                placement: WakePlacement::Default,
            });
        }
        self.enqueue_batch(workspace_id, items);
        Ok(self.workspace_view(&record, true))
    }

    /// 关闭工作区：结束该工作区全部运行实例并卸载运行时，磁盘文件保持不动。
    pub fn close_workspace(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<WorkspaceView> {
        let record = {
            let registry = self.workspace.registry();
            match registry
                .records()
                .iter()
                .find(|item| &item.workspace_id == workspace_id)
            {
                Some(value) => value.clone(),
                None => {
                    return Err(CogxError::not_found(format!(
                        "workspace not found: {}",
                        workspace_id.as_str()
                    ))
                    .into());
                }
            }
        };
        {
            let mut workspaces = self.workspace.runtimes_mut();
            workspaces.remove(workspace_id);
        }
        let targets = {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut targets: Vec<(String, PluginMode)> = Vec::new();
            for entry in tokens.plugin_instances() {
                if entry.workspace_id.as_ref() != Some(workspace_id) {
                    continue;
                }
                let Some(domain) = entry.domain() else {
                    continue;
                };
                let Some(mode) = entry.plugin_mode else {
                    continue;
                };
                targets.push((domain, mode));
            }
            targets
        };
        for (domain, mode) in targets {
            self.terminate_instance(&domain, None, false, |_| {});
            if mode == PluginMode::Solo {
                self.request_window(WindowRequest::CloseSolo { domain });
            }
        }
        // 关闭该工作区的独立分屏预设窗与独立 Dock 窗，清理宿主能力令牌与批量队列。
        let (open_presets, dock_window_open) = {
            let mut open_presets = Vec::new();
            let mut dock_window_open = false;
            {
                let tokens = self
                    .tokens
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                for (_, entry) in tokens.capability_entries(workspace_id) {
                    if entry.embedded {
                        continue;
                    }
                    match entry.capability {
                        Some(HostCapability::Preset(preset_id)) => open_presets.push(preset_id),
                        Some(HostCapability::Dock) => dock_window_open = true,
                        None => {}
                    }
                }
            }
            (open_presets, dock_window_open)
        };
        for preset_id in open_presets {
            self.request_window(WindowRequest::ClosePresets {
                workspace_id: workspace_id.clone(),
                preset_id,
            });
        }
        if dock_window_open {
            self.request_window(WindowRequest::CloseDock {
                workspace_id: workspace_id.clone(),
            });
        }
        self.revoke_workspace_capabilities(workspace_id);
        {
            let mut queues = self.workspace.batch_queues();
            queues.remove(workspace_id);
        }
        self.request_window(WindowRequest::CloseWorkspace {
            workspace_id: workspace_id.clone(),
        });
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.broadcast_host_event(
            "plugins-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.lifecycle",
            "CLOSED",
            Some(format!("name={}", record.name).as_str()),
        );
        Ok(self.workspace_view(&record, false))
    }

    /// 设置工作区是否随 CogX 启动自动打开，并广播工作区列表变化。
    pub fn set_workspace_open_on_startup(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        open_on_startup: bool,
    ) -> anyhow::Result<WorkspaceView> {
        let record = {
            let mut registry = self.workspace.registry();
            registry.set_open_on_startup(workspace_id, open_on_startup)?
        };
        let open = self.is_workspace_open(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.manage",
            "STARTUP_UPDATED",
            Some(format!("open_on_startup={open_on_startup}").as_str()),
        );
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, open))
    }

    /// 工作区已无任何存活归属窗口与运行实例时，自动卸载运行时并广播关闭状态。
    ///
    /// 仅在接入真实 Tauri 窗口层时启用；通知/确认浮窗归属控制中心，不计入工作区存活。
    pub fn unload_workspace_if_idle(&self, workspace_id: &WorkspaceId) {
        if !self.has_tauri_window_layer() {
            return;
        }
        if !self.workspace_is_idle(workspace_id) {
            return;
        }
        let removed = {
            let mut workspaces = self.workspace.runtimes_mut();
            workspaces.remove(workspace_id)
        };
        if removed.is_none() {
            return;
        }
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.lifecycle",
            "AUTO_CLOSED",
            Some("all workspace windows and plugin instances are closed"),
        );
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.broadcast_host_event(
            "plugins-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
    }

    /// 结束承载在指定窗口里的插件实例（例如工作区主窗关闭时其 Dock iframe 全部终止）；返回结束数量。
    pub fn terminate_instances_in_window(
        &self,
        workspace_id: &WorkspaceId,
        window_label: &str,
    ) -> usize {
        let mut domains: Vec<String> = Vec::new();
        {
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for entry in tokens.plugin_instances() {
                if entry.workspace_id.as_ref() == Some(workspace_id)
                    && entry.window_label.as_deref() == Some(window_label)
                    && let Some(domain) = entry.domain()
                {
                    domains.push(domain);
                }
            }
        }
        let mut terminated = 0usize;
        for domain in domains {
            if self
                .terminate_instance(&domain, None, false, |_| {})
                .is_some()
            {
                terminated += 1;
            }
        }
        terminated
    }
}
