//! 插件故障处理：按弹窗用户选择重启、终止或按误报忽略，并记录系统日志。

use std::sync::Arc;

use cogx_core::contract::PluginFault;
use cogx_core::contract::PluginFaultAction;
use cogx_core::contract::PluginId;
use cogx_core::contract::PresetId;
use cogx_core::contract::WorkspaceId;

use super::plugins::WakeOptions;
use crate::state::ServerState;
use crate::window::WindowRequest;

impl ServerState {
    /// 处理故障弹窗的用户选择；返回是否找到了对应挂起故障。
    pub(crate) fn resolve_plugin_fault(
        self: &Arc<Self>,
        fault_id: &str,
        action: PluginFaultAction,
    ) -> anyhow::Result<bool> {
        let Some(fault) = self.take_fault(fault_id) else {
            return Ok(false);
        };
        match action {
            PluginFaultAction::Dismiss => {
                self.close_fault_dialog(fault_id);
                self.log_fault_action(&fault, "DISMISSED", fault_id);
                Ok(true)
            }
            PluginFaultAction::Terminate => {
                self.terminate_plugin_instance(&fault.workspace_id, &fault.plugin_id);
                self.notify_plugins_changed(&fault.workspace_id);
                self.close_fault_dialog(fault_id);
                self.log_fault_action(&fault, "TERMINATED", fault_id);
                Ok(true)
            }
            PluginFaultAction::Restart => {
                let preset_id = self.plugin_preset_id(&fault.workspace_id, &fault.plugin_id);
                let options = WakeOptions {
                    force_mode: None,
                    window_label_override: None,
                    preset_id,
                    notify_failure: true,
                    focus_when_running: false,
                };
                match self.restart_plugin_with_options(
                    &fault.workspace_id,
                    &fault.plugin_id,
                    options,
                ) {
                    Ok(_) => {
                        self.close_fault_dialog(fault_id);
                        self.log_fault_action(&fault, "RESTARTED", fault_id);
                        Ok(true)
                    }
                    Err(error) => {
                        // 重启失败保留弹窗，让用户改选终止或忽略。
                        self.restore_fault(fault_id.to_string(), fault.clone());
                        self.logger.log_system(
                            "error",
                            Some(&fault.workspace_id),
                            Some(&fault.plugin_id),
                            "plugin.fault",
                            "RESTART_FAILED",
                            Some(format!("{fault_id}: {error}").as_str()),
                        );
                        self.notify_plugin_wake_failed(
                            &fault.workspace_id,
                            &fault.plugin_id,
                            &error,
                        );
                        Err(error)
                    }
                }
            }
        }
    }

    // 请求窗口层关闭故障弹窗。
    fn close_fault_dialog(&self, fault_id: &str) {
        self.request_window(WindowRequest::CloseFaultDialog {
            fault_id: fault_id.to_string(),
        });
    }

    // 记录用户对故障弹窗的处理结果。
    fn log_fault_action(&self, fault: &PluginFault, result: &str, fault_id: &str) {
        self.logger.log_system(
            "info",
            Some(&fault.workspace_id),
            Some(&fault.plugin_id),
            "plugin.fault",
            result,
            Some(fault_id),
        );
    }

    // 读取实例当前承载的预设标识，重启时保留归属。
    fn plugin_preset_id(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> Option<PresetId> {
        let tokens = match self.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens
            .find_plugin(workspace_id, plugin_id)
            .and_then(|(_, entry)| entry.preset_id)
    }
}
