//! 工作区打开/关闭：加载与卸载运行时、随工作区启动、空闲自动关闭与按窗口终止实例。

mod close;

use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PresetId;
use crate::contract::StartupTargetKind;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceView;
use crate::identity::HostCapability;
use crate::lock_recover;
use crate::runtime::state::CoreRuntime;
use crate::runtime::window_request::WindowRequest;
use crate::runtime::workspace::WakeOptions;
use crate::runtime::workspace::WorkspaceRuntime;
use serde_json::json;
use std::sync::Arc;

impl CoreRuntime {
    /// 打开工作区：校验并刷新登记信息、加载运行时、自动打开随工作区启用的插件。
    ///
    /// 已打开时只重新请求窗口层聚焦，不重复加载。
    pub fn open_workspace(&self, workspace_id: &WorkspaceId) -> anyhow::Result<WorkspaceView> {
        let existing = {
            let workspaces = self.workspace.runtimes();
            workspaces.get(workspace_id).cloned()
        };
        if let Some(runtime) = existing {
            // 运行时可能只是被 Solo 独立窗口按需加载或主窗已关闭后残留，此时仍需补齐主窗依赖的服务。
            let main_window_open = self.is_workspace_open(workspace_id);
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
            self.request_workspace_window_open(
                workspace_id,
                self.workspace_display_name(workspace_id),
            );
            if !main_window_open {
                self.ensure_workspace_window_services(workspace_id, &runtime);
                self.restore_workspace_tabs(workspace_id, &runtime);
                self.start_workspace_auto_targets(workspace_id, &runtime);
                self.broadcast_host_event(
                    crate::contract::HOST_EVENT_PLUGINS_CHANGED,
                    json!({ "workspace_id": workspace_id.as_str() }),
                );
            }
            self.broadcast_host_event(
                crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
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
            let store = lock_recover(&runtime.store);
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
        // 先请求主窗并补齐服务，再恢复标签并唤醒插件，避免恢复过程重复触发打开工作区。
        self.request_workspace_window_open(workspace_id, record.name.clone());
        self.ensure_workspace_window_services(workspace_id, &runtime);
        self.restore_workspace_tabs(workspace_id, &runtime);
        self.start_workspace_auto_targets(workspace_id, &runtime);
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_PLUGINS_CHANGED,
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
        Ok(self.workspace_view(&record, true))
    }

    // 请求窗口层打开或聚焦主窗：先标记 Opening 阶段，异步窗口层完成令牌签发前不会触发空闲卸载。
    fn request_workspace_window_open(&self, workspace_id: &WorkspaceId, name: String) {
        if self.can_request_window() {
            self.workspace.mark_window_opening(workspace_id);
        } else {
            self.workspace.clear_window_phase(workspace_id);
        }
        self.request_window(WindowRequest::OpenWorkspace {
            workspace_id: workspace_id.clone(),
            name,
        });
    }

    // 启动随工作区主窗启动的插件或分屏预设；重复启动由调度器合并，单个失败只记日志。
    fn start_workspace_auto_targets(&self, workspace_id: &WorkspaceId, runtime: &WorkspaceRuntime) {
        let meta = crate::read_workspace_meta(&runtime.root);
        for target in meta.preferences.auto_start {
            match target.kind {
                StartupTargetKind::Plugin => match PluginId::parse(&target.target_id) {
                    Ok(plugin_id) => {
                        if let Err(error) = self.open_plugin_internal(
                            workspace_id,
                            &plugin_id,
                            WakeOptions {
                                focus_when_running: false,
                                notify_failure: false,
                                ..WakeOptions::default()
                            },
                        ) {
                            self.logger.log_system(
                                "warn",
                                Some(workspace_id),
                                Some(&plugin_id),
                                "plugin.auto_start",
                                "FAILED",
                                Some(error.to_string().as_str()),
                            );
                        }
                    }
                    Err(error) => self.logger.log_system(
                        "warn",
                        Some(workspace_id),
                        None,
                        "plugin.auto_start",
                        "INVALID_ARGUMENT",
                        Some(error.to_string().as_str()),
                    ),
                },
                StartupTargetKind::Preset => match PresetId::parse(&target.target_id) {
                    Ok(preset_id) => {
                        if let Err(error) = self.open_preset(workspace_id, &preset_id) {
                            self.logger.log_system(
                                "warn",
                                Some(workspace_id),
                                None,
                                "preset.auto_start",
                                "FAILED",
                                Some(error.to_string().as_str()),
                            );
                        }
                    }
                    Err(error) => self.logger.log_system(
                        "warn",
                        Some(workspace_id),
                        None,
                        "preset.auto_start",
                        "INVALID_ARGUMENT",
                        Some(error.to_string().as_str()),
                    ),
                },
            }
        }
    }

    // 工作区主窗打开所需服务：程序坞能力令牌。
    fn ensure_workspace_window_services(
        &self,
        workspace_id: &WorkspaceId,
        runtime: &WorkspaceRuntime,
    ) {
        // 程序坞能力令牌：默认寄生于主窗；配置为 detached 时改为独立 dock.html 窗口形态。
        let dock_config = {
            let store = lock_recover(&runtime.dock_store);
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
    }

    /// 加载工作区运行时但不打开工作区主窗，供 Solo 独立窗口在未打开工作区时使用。
    ///
    /// 已加载时直接返回现有运行时；不请求主窗、不创建 Dock 能力、不触发随工作区启动队列。
    pub fn ensure_workspace_runtime_loaded(
        &self,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<Arc<WorkspaceRuntime>> {
        let existing = {
            let workspaces = self.workspace.runtimes();
            workspaces.get(workspace_id).cloned()
        };
        if let Some(runtime) = existing {
            return Ok(runtime);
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
        {
            let mut workspaces = self.workspace.runtimes_mut();
            workspaces.insert(workspace_id.clone(), Arc::clone(&runtime));
        }
        self.workspace.mark_window_deferred(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.lifecycle",
            "RUNTIME_LOADED",
            Some(format!("name={} window=deferred", record.name).as_str()),
        );
        Ok(runtime)
    }

    /// 关闭工作区（管理类完整关闭）：结束全部运行实例与独立窗口并卸载运行时；磁盘文件保留。
    ///
    /// 用于注销、移动与重新定位等需要彻底释放工作区的管理操作。
    pub fn close_workspace(&self, workspace_id: &WorkspaceId) -> anyhow::Result<WorkspaceView> {
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)?
        };
        self.save_or_clear_tab_snapshot(workspace_id);
        self.shutdown_workspace_instances_and_windows(workspace_id);
        self.request_window(WindowRequest::CloseWorkspace {
            workspace_id: workspace_id.clone(),
        });
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_PLUGINS_CHANGED,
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

    // 卸下运行时：结束全部插件实例并关闭 Solo、预设与独立 Dock 窗口，清理能力令牌与批量队列。
    fn shutdown_workspace_instances_and_windows(&self, workspace_id: &WorkspaceId) {
        // 工作区关闭/注销时停止并清空属于该工作区的全部壁纸槽位。
        self.clear_wallpaper_slots_for_workspace(workspace_id);
        {
            let mut workspaces = self.workspace.runtimes_mut();
            workspaces.remove(workspace_id);
        }
        self.workspace.clear_window_phase(workspace_id);
        let targets = {
            let tokens = lock_recover(&self.tokens);
            let mut targets: Vec<(String, PluginMode, Option<String>)> = Vec::new();
            for entry in tokens.plugin_instances() {
                if entry.workspace_id() != Some(workspace_id) {
                    continue;
                }
                let Some(domain) = entry.domain() else {
                    continue;
                };
                let Some(mode) = entry.plugin_mode() else {
                    continue;
                };
                let window_label = entry
                    .solo_window()
                    .map(|window| window.label.clone())
                    .or_else(|| entry.window_label().map(str::to_string));
                targets.push((domain, mode, window_label));
            }
            targets
        };
        for (domain, mode, window_label) in targets {
            self.terminate_instance(&domain, None, false, |_| {});
            if mode == PluginMode::Solo
                && let Some(window_label) = window_label
            {
                self.request_window(WindowRequest::CloseSolo {
                    domain,
                    window_label,
                });
            }
        }
        // 关闭该工作区的独立分屏预设窗与独立 Dock 窗，清理宿主能力令牌与批量队列。
        let (open_presets, dock_window_open) = {
            let mut open_presets = Vec::new();
            let mut dock_window_open = false;
            {
                let tokens = lock_recover(&self.tokens);
                for (_, entry) in tokens.capability_entries(workspace_id) {
                    if entry.embedded() {
                        continue;
                    }
                    match entry.capability() {
                        Some(HostCapability::Preset(preset_id)) => {
                            open_presets.push(preset_id.clone());
                        }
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
        // 关闭该工作区的文件预览与详情窗口，并回收对应宿主窗口令牌。
        for label in self.workspace_auxiliary_window_labels(workspace_id) {
            self.request_window(WindowRequest::CloseHostWindow {
                window_label: label.clone(),
            });
            self.revoke_host_window(&label);
        }
        self.revoke_workspace_capabilities(workspace_id);
    }

    /// 工作区已无任何存活归属窗口与运行实例时，自动卸载运行时并广播关闭状态。
    ///
    /// 仅在接入真实 Tauri 窗口层时启用；通知/确认浮窗归属控制中心，不计入工作区存活。
    pub fn unload_workspace_if_idle(&self, workspace_id: &WorkspaceId) {
        if !self.has_tauri_window_layer() {
            return;
        }
        if !self.workspace_is_idle(workspace_id) {
            // 主窗已关闭但仍有 Solo 实例等存活内容时，广播工作区状态变化以同步“已关闭”标记。
            self.broadcast_host_event(
                crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
                json!({ "workspace_id": workspace_id.as_str() }),
            );
            return;
        }
        let removed = {
            let mut workspaces = self.workspace.runtimes_mut();
            workspaces.remove(workspace_id)
        };
        if removed.is_none() {
            return;
        }
        self.workspace.clear_window_phase(workspace_id);
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.lifecycle",
            "AUTO_CLOSED",
            Some("all workspace windows and plugin instances are closed"),
        );
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_PLUGINS_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
    }

    /// 结束承载在指定窗口里的插件实例（例如工作区主窗关闭时其 Dock iframe 全部终止）；返回结束数量。
    pub fn terminate_instances_in_window(
        &self,
        workspace_id: &WorkspaceId,
        window_label: &str,
    ) -> usize {
        self.stop_plugins(
            workspace_id,
            &crate::runtime::state::PluginStopScope::Window {
                window_label: window_label.to_string(),
            },
        )
    }
}
