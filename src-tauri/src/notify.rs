//! 通知卡窗与确认浮窗的共享模型：限流规则、待点击通知与挂起确认请求。

use cogx_core::RateRule;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use serde_json::Value;
use tokio::sync::oneshot;

/// 通知限流规则：2 秒内合并为一次，一分钟最多 15 次。
pub const NOTIFY_RULE: RateRule = RateRule {
    window_ms: 60_000,
    min_interval_ms: 2_000,
    merge_within_interval: true,
    max_per_window: 15,
};

/// 确认限流规则：500 毫秒内拒绝，一分钟最多 30 次。
pub const CONFIRM_RULE: RateRule = RateRule {
    window_ms: 60_000,
    min_interval_ms: 500,
    merge_within_interval: false,
    max_per_window: 30,
};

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
