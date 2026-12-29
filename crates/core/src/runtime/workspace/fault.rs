//! 插件故障处理：按弹窗用户选择重启、终止或按误报忽略，并记录系统日志。

use crate::contract::PluginFault;
use crate::contract::PluginFaultAction;

use super::plugins::WakeOptions;
use crate::runtime::state::CoreRuntime;
use crate::runtime::window_request::WindowRequest;

impl CoreRuntime {
    /// 处理故障弹窗的用户选择；返回是否找到了对应挂起故障。
    pub fn resolve_plugin_fault(
        &self,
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
                let options = WakeOptions {
                    notify_failure: true,
                    preserve_presentation: true,
                    ..WakeOptions::default()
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
}
