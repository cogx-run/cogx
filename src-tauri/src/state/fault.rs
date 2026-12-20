//! 插件故障挂起记录：登记待用户处理的故障弹窗，支持去重、取出、放回与清理。

use cogx_core::contract::PluginFault;

use super::ServerState;

impl ServerState {
    /// 登记一条待处理的故障记录，键为故障弹窗编号。
    pub(crate) fn remember_fault(&self, id: String, fault: PluginFault) {
        let mut pending = match self.pending_faults.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        pending.insert(id, fault);
    }

    /// 取出并移除指定编号的故障记录；不存在返回 None。
    pub(crate) fn take_fault(&self, id: &str) -> Option<PluginFault> {
        let mut pending = match self.pending_faults.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        pending.remove(id)
    }

    /// 放回尚未处理成功的故障记录，保留故障弹窗继续等待用户选择。
    pub(crate) fn restore_fault(&self, id: String, fault: PluginFault) {
        self.remember_fault(id, fault);
    }

    /// 弹窗被关闭或故障已失效时移除记录。
    pub(crate) fn forget_fault(&self, id: &str) {
        let mut pending = match self.pending_faults.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        pending.remove(id);
    }

    /// 判断同一插件同一类型故障是否已有挂起记录，避免重复弹窗。
    pub(crate) fn has_pending_fault(&self, fault: &PluginFault) -> bool {
        let pending = match self.pending_faults.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for item in pending.values() {
            if item.workspace_id == fault.workspace_id
                && item.plugin_id == fault.plugin_id
                && item.kind == fault.kind
            {
                return true;
            }
        }
        false
    }
}
