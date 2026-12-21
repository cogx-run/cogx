//! 弹窗服务：内存中挂起的通知记录、确认请求、故障记录与弹窗编号生成。

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use cogx_core::contract::PluginFault;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;

use crate::notify::NotificationRecord;
use crate::notify::PendingConfirm;

/// 宿主弹窗状态：通知点击记录、挂起确认、挂起故障与统一编号计数。
#[derive(Default)]
pub(crate) struct DialogService {
    /// 尚未点击或自动消失的通知记录；键为通知编号。
    notifications: Mutex<HashMap<String, NotificationRecord>>,
    /// 等待用户应答的确认请求；键为请求编号。
    pending_confirms: Mutex<HashMap<String, PendingConfirm>>,
    /// 等待用户处理的插件故障记录；键为故障编号。
    pending_faults: Mutex<HashMap<String, PluginFault>>,
    /// 通知与确认窗口编号自增计数器。
    next_id: AtomicU64,
}

impl DialogService {
    /// 生成新的通知或确认弹窗编号（`n-1`、`n-2`…）。
    pub(crate) fn next_notification_id(&self) -> String {
        let value = self.next_id.fetch_add(1, Ordering::SeqCst);
        format!("n-{}", value + 1)
    }

    /// 登记一条待点击通知的原始数据。
    pub(crate) fn remember_notification(&self, id: String, record: NotificationRecord) {
        let mut notifications = self
            .notifications
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        notifications.insert(id, record);
    }

    /// 取出并移除一条通知记录；不存在返回 None。
    pub(crate) fn take_notification(&self, id: &str) -> Option<NotificationRecord> {
        let mut notifications = self
            .notifications
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        notifications.remove(id)
    }

    /// 移除一条通知记录（不触发点击回调）。
    pub(crate) fn forget_notification(&self, id: &str) {
        let mut notifications = self
            .notifications
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        notifications.remove(id);
    }

    /// 登记一个挂起的确认请求。
    pub(crate) fn insert_pending_confirm(&self, request_id: String, pending: PendingConfirm) {
        let mut confirms = self
            .pending_confirms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        confirms.insert(request_id, pending);
    }

    /// 响应确认请求：移除挂起项并发送结果；返回是否找到了挂起项。
    pub(crate) fn resolve_pending_confirm(&self, request_id: &str, confirmed: bool) -> bool {
        let pending = {
            let mut confirms = self
                .pending_confirms
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            confirms.remove(request_id)
        };
        let Some(pending) = pending else {
            return false;
        };
        let _ = pending.sender.send(confirmed);
        true
    }

    /// 取出并移除指定实例的全部挂起确认，返回被取消的请求编号与等待方句柄。
    pub(crate) fn take_confirms_for_instance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) -> (Vec<String>, Vec<PendingConfirm>) {
        let mut removed: Vec<PendingConfirm> = Vec::new();
        let mut request_ids: Vec<String> = Vec::new();
        let mut confirms = self
            .pending_confirms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let keys: Vec<String> = confirms.keys().cloned().collect();
        for key in keys {
            let matched = match confirms.get(&key) {
                Some(pending) => {
                    &pending.workspace_id == workspace_id && &pending.plugin_id == plugin_id
                }
                None => false,
            };
            if matched && let Some(pending) = confirms.remove(&key) {
                removed.push(pending);
                request_ids.push(key);
            }
        }
        (request_ids, removed)
    }

    /// 登记一条待处理的故障记录，键为故障弹窗编号。
    pub(crate) fn remember_fault(&self, id: String, fault: PluginFault) {
        let mut pending = self
            .pending_faults
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        pending.insert(id, fault);
    }

    /// 取出并移除指定编号的故障记录；不存在返回 None。
    pub(crate) fn take_fault(&self, id: &str) -> Option<PluginFault> {
        let mut pending = self
            .pending_faults
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        pending.remove(id)
    }

    /// 弹窗被关闭或故障已失效时移除记录。
    pub(crate) fn forget_fault(&self, id: &str) {
        let mut pending = self
            .pending_faults
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        pending.remove(id);
    }

    /// 判断同一插件同一类型故障是否已有挂起记录，避免重复弹窗。
    pub(crate) fn has_pending_fault(&self, fault: &PluginFault) -> bool {
        let pending = self
            .pending_faults
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
