//! 通知、确认与调用限流：待点击通知记录、挂起确认应答与按实例清理。

use std::sync::atomic::Ordering;

use cogx_core::RateDecision;
use cogx_core::RateKey;
use cogx_core::RateRule;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::time::now_unix_ms;

use super::ServerState;
use crate::notify::NotificationRecord;
use crate::notify::PendingConfirm;
use crate::window::WindowRequest;

impl ServerState {
    /// 生成新的通知或确认窗口编号，用于窗口标签与前端回调定位。
    pub fn next_notification_id(&self) -> String {
        let value = self.next_notification_id.fetch_add(1, Ordering::SeqCst);
        format!("n-{}", value + 1)
    }

    /// 检查一次插件 API 调用是否触发限流，并维护窗口计数。
    pub(crate) fn check_rate_limit(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        method: &str,
        rule: RateRule,
    ) -> RateDecision {
        let key = RateKey::new(workspace_id, plugin_id, method);
        let mut limiter = match self.rate_limiter.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        limiter.check(key, now_unix_ms(), rule)
    }

    // 清空指定实例的限流窗口计数。
    pub(super) fn clear_rate_limits(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        let mut limiter = match self.rate_limiter.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        limiter.clear_instance(workspace_id, plugin_id);
    }

    /// 登记一条待点击通知的原始数据。
    pub(crate) fn remember_notification(&self, id: String, record: NotificationRecord) {
        let mut notifications = match self.notifications.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        notifications.insert(id, record);
    }

    /// 取出并移除一条通知记录；不存在返回 None。
    pub(crate) fn take_notification(&self, id: &str) -> Option<NotificationRecord> {
        let mut notifications = match self.notifications.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        notifications.remove(id)
    }

    /// 移除一条通知记录（不触发点击回调）。
    pub(crate) fn forget_notification(&self, id: &str) {
        let mut notifications = match self.notifications.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        notifications.remove(id);
    }

    /// 登记一个挂起的确认请求。
    pub(crate) fn insert_pending_confirm(&self, request_id: String, pending: PendingConfirm) {
        let mut confirms = match self.pending_confirms.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        confirms.insert(request_id, pending);
    }

    /// 响应确认请求：移除挂起项并向等待中的插件请求发送结果；返回是否找到了挂起项。
    pub(crate) fn resolve_pending_confirm(&self, request_id: &str, confirmed: bool) -> bool {
        let pending = {
            let mut confirms = match self.pending_confirms.lock() {
                Ok(value) => value,
                Err(poisoned) => poisoned.into_inner(),
            };
            confirms.remove(request_id)
        };
        let Some(pending) = pending else {
            return false;
        };
        let _ = pending.sender.send(confirmed);
        true
    }

    /// 窗口被关闭（点 X 或销毁）时按取消处理挂起确认；已应答的请求不再处理。
    pub(crate) fn cancel_pending_confirm(&self, request_id: &str) {
        let _ = self.resolve_pending_confirm(request_id, false);
    }

    // 实例结束时：把该实例的挂起确认全部按取消处理并关闭对应窗口。
    pub(super) fn cancel_confirms_for_instance(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
    ) {
        let mut removed: Vec<PendingConfirm> = Vec::new();
        let mut request_ids: Vec<String> = Vec::new();
        {
            let mut confirms = match self.pending_confirms.lock() {
                Ok(value) => value,
                Err(poisoned) => poisoned.into_inner(),
            };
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
        }
        for pending in removed {
            let _ = pending.sender.send(false);
        }
        for request_id in request_ids {
            self.request_window(WindowRequest::CloseConfirm { request_id });
        }
    }
}
