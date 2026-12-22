//! 插件 API 节流与次数上限：按实例 + 方法维护窗口计数，支持“合并”和拒绝两种策略。

use std::collections::HashMap;

use crate::contract::PluginId;
use crate::contract::WorkspaceId;

/// 单条限流规则。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateRule {
    /// 统计窗口长度（毫秒），通常为一分钟。
    pub window_ms: i64,
    /// 两次实际执行的最小间隔（毫秒）。
    pub min_interval_ms: i64,
    /// 间隔内再次调用是否合并为一次（返回成功但不执行）；false 则直接拒绝。
    pub merge_within_interval: bool,
    /// 单个窗口内允许收到的请求总量（含被节流丢弃的）。
    pub max_per_window: u32,
}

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

/// 打开外部地址限流规则：1 秒内拒绝，一分钟最多 15 次。
pub const OPEN_URL_RULE: RateRule = RateRule {
    window_ms: 60_000,
    min_interval_ms: 1_000,
    merge_within_interval: false,
    max_per_window: 15,
};

/// 插件唤醒限流规则：300 毫秒内拒绝，一分钟最多 60 次。
pub const PLUGIN_RUN_RULE: RateRule = RateRule {
    window_ms: 60_000,
    min_interval_ms: 300,
    merge_within_interval: false,
    max_per_window: 60,
};

/// `emit` 限流规则：一秒最多 100 次，不节流，超限直接拒绝。
pub const EMIT_RULE: RateRule = RateRule {
    window_ms: 1_000,
    min_interval_ms: 0,
    merge_within_interval: false,
    max_per_window: 100,
};

/// 授权提示申请规则：2 秒内只弹一次，一分钟最多 10 次。
pub const AUTH_REQUEST_RULE: RateRule = RateRule {
    window_ms: 60_000,
    min_interval_ms: 2_000,
    merge_within_interval: true,
    max_per_window: 10,
};

/// 分发层按方法查表使用的限流规格：方法名、限流键、规则、日志细节与是否提示控制中心。
///
/// 规则表集中放在这里，后续做“按工作区覆盖”时只需替换查表结果，不改分发逻辑。
pub struct MethodRateLimit {
    /// 插件 API 方法名。
    pub method: &'static str,
    /// 限流键与日志里使用的方法名（与 `method` 不同时取业务名，如 `events.emit` 记 `emit`）。
    pub key: &'static str,
    /// 具体规则。
    pub rule: RateRule,
    /// 限流日志里的规则摘要。
    pub detail: &'static str,
    /// 首次触发拒绝时是否通知控制中心弹出提示。
    pub alert: bool,
}

/// 各插件方法的默认限流规则：只覆盖高风险方法，正常读写类 API 不限流。
pub const METHOD_RATE_LIMITS: [MethodRateLimit; 6] = [
    MethodRateLimit {
        method: "notify",
        key: "notify",
        rule: NOTIFY_RULE,
        detail: "limit=15 window=60s",
        alert: true,
    },
    MethodRateLimit {
        method: "confirm",
        key: "confirm",
        rule: CONFIRM_RULE,
        detail: "limit=30 window=60s interval=500ms",
        alert: false,
    },
    MethodRateLimit {
        method: "openUrl",
        key: "openUrl",
        rule: OPEN_URL_RULE,
        detail: "limit=15 window=60s interval=1000ms",
        alert: false,
    },
    MethodRateLimit {
        method: "requestAuth",
        key: "requestAuth",
        rule: AUTH_REQUEST_RULE,
        detail: "limit=10 window=60s interval=2000ms",
        alert: false,
    },
    MethodRateLimit {
        method: "plugin.run",
        key: "plugin.run",
        rule: PLUGIN_RUN_RULE,
        detail: "limit=60 window=60s interval=300ms",
        alert: false,
    },
    MethodRateLimit {
        method: "events.emit",
        key: "emit",
        rule: EMIT_RULE,
        detail: "limit=100 window=1s",
        alert: false,
    },
];

/// 按分发方法名查默认限流规则；没有规则返回 `None`（不限流）。
pub fn method_rate_limit(method: &str) -> Option<&'static MethodRateLimit> {
    METHOD_RATE_LIMITS.iter().find(|item| item.method == method)
}

/// 限流判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateDecision {
    /// 正常放行并执行。
    Allow,
    /// 间隔内合并为一次：返回成功但不产生新动作。
    Merge,
    /// 超限拒绝；`first_in_window` 标记该窗口内是否首次拒绝（用于日志聚合）。
    RateLimited { first_in_window: bool },
}

/// 限流键：工作区 + 插件 + 方法。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RateKey {
    /// 调用方所属工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 调用方插件标识。
    pub plugin_id: PluginId,
    /// 被限流的 API 方法名。
    pub method: String,
}

impl RateKey {
    /// 构造限流键。
    pub fn new(workspace_id: &WorkspaceId, plugin_id: &PluginId, method: &str) -> Self {
        Self {
            workspace_id: workspace_id.clone(),
            plugin_id: plugin_id.clone(),
            method: method.to_string(),
        }
    }
}

#[derive(Debug)]
struct Bucket {
    window_start: i64,
    count: u32,
    last_allowed_at: Option<i64>,
    denial_logged: bool,
}

/// 限流器内存状态：按调用方提供的键保存窗口计数。
#[derive(Debug, Default)]
pub struct RateLimiter {
    buckets: HashMap<RateKey, Bucket>,
}

impl RateLimiter {
    /// 创建空的限流器状态。
    pub fn new() -> Self {
        Self::default()
    }

    /// 检查一次调用：先累计窗口请求总量，再按最小间隔决定合并/拒绝/放行。
    pub fn check(&mut self, key: RateKey, now_ms: i64, rule: RateRule) -> RateDecision {
        let bucket = self.buckets.entry(key).or_insert(Bucket {
            window_start: now_ms,
            count: 0,
            last_allowed_at: None,
            denial_logged: false,
        });
        if now_ms.saturating_sub(bucket.window_start) >= rule.window_ms {
            bucket.window_start = now_ms;
            bucket.count = 0;
            bucket.denial_logged = false;
        }
        bucket.count = bucket.count.saturating_add(1);
        if bucket.count > rule.max_per_window {
            return rate_limited(bucket);
        }
        if let Some(last) = bucket.last_allowed_at
            && now_ms.saturating_sub(last) < rule.min_interval_ms
        {
            if rule.merge_within_interval {
                return RateDecision::Merge;
            }
            return rate_limited(bucket);
        }
        bucket.last_allowed_at = Some(now_ms);
        RateDecision::Allow
    }

    /// 实例结束时清理该实例的全部限流记录。
    pub fn clear_instance(&mut self, workspace_id: &WorkspaceId, plugin_id: &PluginId) {
        self.buckets
            .retain(|key, _| &key.workspace_id != workspace_id || &key.plugin_id != plugin_id);
    }
}

// 记录一次限流拒绝并标记窗口内是否首次拒绝。
fn rate_limited(bucket: &mut Bucket) -> RateDecision {
    let first = !bucket.denial_logged;
    bucket.denial_logged = true;
    RateDecision::RateLimited {
        first_in_window: first,
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
