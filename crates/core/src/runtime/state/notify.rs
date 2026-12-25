//! 通知、确认与限流入口：实际存储由 `dialogs` / `limits` 服务持有，这里提供 CoreRuntime 方法转发。

use crate::RateDecision;
use crate::RateRule;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;
use serde_json::Value;
use serde_json::json;
use tokio::sync::oneshot;

use super::CoreRuntime;
use crate::runtime::window_request::WindowRequest;

/// 一条已发出但尚未被点击/自动消失的通知记录。
#[derive(Debug, Clone)]
pub struct NotificationRecord {
    /// 发出通知的工作区。
    pub workspace_id: WorkspaceId,
    /// 发出通知的插件标识。
    pub plugin_id: PluginId,
    /// 插件传入的原始 `data`，点击时原样推送 `notify-click`。
    pub data: Value,
}

/// 一条等待用户应答的 `cogx.confirm` 请求。
pub struct PendingConfirm {
    /// 发起确认的工作区。
    pub workspace_id: WorkspaceId,
    /// 发起确认的插件标识。
    pub plugin_id: PluginId,
    /// 用户应答通道；关闭窗口或实例结束时发送 false。
    pub sender: oneshot::Sender<bool>,
}

impl CoreRuntime {
    /// 生成新的通知或确认窗口编号，用于窗口标签与前端回调定位。
    pub fn next_notification_id(&self) -> String {
        self.dialogs.next_notification_id()
    }

    /// 检查一次插件 API 调用是否触发限流，并维护窗口计数。
    pub fn check_rate_limit(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        method: &str,
        rule: RateRule,
    ) -> RateDecision {
        self.limits.check(workspace_id, plugin_id, method, rule)
    }

    /// 按窗口聚合记录限流拒绝：同一实例同一方法仅在首次拒绝时写日志。
    pub fn log_rate_limited(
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

    /// 清空指定实例的限流窗口计数与提示标记。
    pub(super) fn clear_rate_limits(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        self.limits.clear_instance(workspace_id, plugin_id);
    }

    /// 首次触发 notify 限流时通知控制中心弹一次提示；控制中心未连接时暂存。
    pub fn emit_rate_limit_alert(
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
        let has_control = self.connections.has_control();
        if has_control {
            self.broadcast_host_event(crate::contract::HOST_EVENT_PLUGIN_RATE_LIMIT, data);
            return;
        }
        self.limits.push_pending_alert(data);
    }

    /// 登记一条待点击通知的原始数据。
    pub fn remember_notification(&self, id: String, record: NotificationRecord) {
        self.dialogs.remember_notification(id, record);
    }

    /// 取出并移除一条通知记录；不存在返回 None。
    pub fn take_notification(&self, id: &str) -> Option<NotificationRecord> {
        self.dialogs.take_notification(id)
    }

    /// 移除一条通知记录（不触发点击回调）。
    pub fn forget_notification(&self, id: &str) {
        self.dialogs.forget_notification(id);
    }

    /// 登记一个挂起的确认请求。
    pub fn insert_pending_confirm(&self, request_id: String, pending: PendingConfirm) {
        self.dialogs.insert_pending_confirm(request_id, pending);
    }

    /// 响应确认请求：移除挂起项并向等待中的插件请求发送结果；返回是否找到了挂起项。
    pub fn resolve_pending_confirm(&self, request_id: &str, confirmed: bool) -> bool {
        self.dialogs.resolve_pending_confirm(request_id, confirmed)
    }

    /// 窗口被关闭（点 X 或销毁）时按取消处理挂起确认；已应答的请求不再处理。
    pub fn cancel_pending_confirm(&self, request_id: &str) {
        let _ = self.resolve_pending_confirm(request_id, false);
    }

    /// 实例结束时：把该实例的挂起确认全部按取消处理并关闭对应窗口。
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
