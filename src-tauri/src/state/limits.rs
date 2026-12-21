//! 限流服务：维护插件 API 滑动窗口、通知超限提示去重/离线暂存与出网并发闸门。

use std::collections::HashSet;
use std::sync::Mutex;

use cogx_core::RateDecision;
use cogx_core::RateKey;
use cogx_core::RateLimiter;
use cogx_core::RateRule;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::time::now_unix_ms;
use serde_json::Value;

use super::fetch_limits::FetchLimits;

/// 限流状态集合：计数、超限提示去重与暂存、出网并发闸门统一由本服务持有。
pub(crate) struct LimitService {
    /// 各插件 API 的滑动窗口状态。
    limiter: Mutex<RateLimiter>,
    /// 已弹过 notify 超限提示的插件键（`工作区/插件`）。
    alerted: Mutex<HashSet<String>>,
    /// 控制中心尚未连接时暂存的限流提示数据。
    pending_alerts: Mutex<Vec<Value>>,
    /// 出网 fetch 并发闸门；锁只覆盖状态读写，不跨异步等待持有。
    pub(crate) fetch: Mutex<FetchLimits>,
}

impl Default for LimitService {
    fn default() -> Self {
        Self {
            limiter: Mutex::new(RateLimiter::new()),
            alerted: Mutex::new(HashSet::new()),
            pending_alerts: Mutex::new(Vec::new()),
            fetch: Mutex::new(FetchLimits::default()),
        }
    }
}

impl LimitService {
    /// 检查一次插件 API 调用是否触发限流，并推进当前窗口计数。
    pub(crate) fn check(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        method: &str,
        rule: RateRule,
    ) -> RateDecision {
        let key = RateKey::new(workspace_id, plugin_id, method);
        let mut limiter = self
            .limiter
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        limiter.check(key, now_unix_ms(), rule)
    }

    /// 实例结束时清空其限流窗口计数与提示标记。
    pub(crate) fn clear_instance(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        {
            let mut limiter = self
                .limiter
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            limiter.clear_instance(workspace_id, plugin_id);
        }
        let key = alert_key(workspace_id, plugin_id);
        let mut alerted = self
            .alerted
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        alerted.remove(&key);
    }

    /// 为一次 notify 超限提示抢占首次弹窗资格；同一实例只允许成功一次。
    pub(crate) fn claim_alert(&self, workspace_id: &WorkspaceId, plugin_id: &PluginId) -> bool {
        let key = alert_key(workspace_id, plugin_id);
        let mut alerted = self
            .alerted
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        alerted.insert(key)
    }

    /// 控制中心离线时暂存一条限流提示，待其连接后补发。
    pub(crate) fn push_pending_alert(&self, data: Value) {
        let mut pending = self
            .pending_alerts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        pending.push(data);
    }

    /// 取出全部暂存的限流提示并清空队列。
    pub(crate) fn take_pending_alerts(&self) -> Vec<Value> {
        let mut pending = self
            .pending_alerts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        std::mem::take(&mut *pending)
    }
}

// 限流提示去重键：工作区短 ID 与插件标识组合。
fn alert_key(workspace_id: &WorkspaceId, plugin_id: &PluginId) -> String {
    format!("{}/{}", workspace_id.as_str(), plugin_id.as_str())
}
