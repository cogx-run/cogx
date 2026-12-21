//! 通知、确认与调用限流：待点击通知记录、挂起确认应答与按实例清理。

use cogx_core::RateDecision;
use cogx_core::RateRule;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use serde_json::json;

use super::ServerState;
use crate::notify::NotificationRecord;
use crate::notify::PendingConfirm;
use crate::window::WindowRequest;

impl ServerState {
    /// 生成新的通知或确认窗口编号，用于窗口标签与前端回调定位。
    pub fn next_notification_id(&self) -> String {
        self.dialogs.next_notification_id()
    }

    /// 检查一次插件 API 调用是否触发限流，并维护窗口计数。
    pub(crate) fn check_rate_limit(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        method: &str,
        rule: RateRule,
    ) -> RateDecision {
        self.limits.check(workspace_id, plugin_id, method, rule)
    }

    /// 按窗口聚合记录限流拒绝：同一实例同一方法仅在首次拒绝时写日志。
    pub(crate) fn log_rate_limited(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        method: &str,
        detail: &str,
        first_in_window: bool,
    ) {
        if !first_in_window {
            return;
        }
        self.logger.log_system(
            "warn",
            Some(workspace_id),
            Some(plugin_id),
            "plugin.rate_limit",
            "RATE_LIMITED",
            Some(format!("method={method} {detail}").as_str()),
        );
    }

    // 清空指定实例的限流窗口计数与提示标记。
    pub(super) fn clear_rate_limits(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        self.limits.clear_instance(workspace_id, plugin_id);
    }

    /// 首次触发 notify 限流时通知控制中心弹一次提示；控制中心未连接时暂存。
    pub(crate) fn emit_rate_limit_alert(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        method: &str,
    ) {
        if !self.limits.claim_alert(workspace_id, plugin_id) {
            return;
        }
        let data = json!({
            "workspace_id": workspace_id.as_str(),
            "plugin_id": plugin_id.as_str(),
            "method": method,
        });
        let has_control = {
            let connections = self
                .host_connections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            connections
                .values()
                .any(|item| matches!(item.scope, cogx_core::HostScope::Control))
        };
        if has_control {
            self.broadcast_host_event("plugin-rate-limit", data);
            return;
        }
        self.limits.push_pending_alert(data);
    }

    /// 登记一条待点击通知的原始数据。
    pub(crate) fn remember_notification(&self, id: String, record: NotificationRecord) {
        self.dialogs.remember_notification(id, record);
    }

    /// 取出并移除一条通知记录；不存在返回 None。
    pub(crate) fn take_notification(&self, id: &str) -> Option<NotificationRecord> {
        self.dialogs.take_notification(id)
    }

    /// 移除一条通知记录（不触发点击回调）。
    pub(crate) fn forget_notification(&self, id: &str) {
        self.dialogs.forget_notification(id);
    }

    /// 登记一个挂起的确认请求。
    pub(crate) fn insert_pending_confirm(&self, request_id: String, pending: PendingConfirm) {
        self.dialogs.insert_pending_confirm(request_id, pending);
    }

    /// 响应确认请求：移除挂起项并向等待中的插件请求发送结果；返回是否找到了挂起项。
    pub(crate) fn resolve_pending_confirm(&self, request_id: &str, confirmed: bool) -> bool {
        self.dialogs.resolve_pending_confirm(request_id, confirmed)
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
        let (request_ids, removed) = self
            .dialogs
            .take_confirms_for_instance(workspace_id, plugin_id);
        for pending in removed {
            let _ = pending.sender.send(false);
        }
        for request_id in request_ids {
            self.request_window(WindowRequest::CloseConfirm { request_id });
        }
    }
}
