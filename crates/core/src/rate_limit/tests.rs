// 限流器（合并、拒绝、窗口计数与实例清理）的单元测试。

use super::RateDecision;
use super::RateKey;
use super::RateLimiter;
use super::RateRule;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;

// 通知规则：2 秒内合并，一分钟最多 15 次。
fn notify_rule() -> RateRule {
    RateRule {
        window_ms: 60_000,
        min_interval_ms: 2_000,
        merge_within_interval: true,
        max_per_window: 15,
    }
}

// 确认规则：500 毫秒内拒绝，一分钟最多 30 次。
fn confirm_rule() -> RateRule {
    RateRule {
        window_ms: 60_000,
        min_interval_ms: 500,
        merge_within_interval: false,
        max_per_window: 30,
    }
}

// 构造测试限流键。
fn sample_key(method: &str) -> anyhow::Result<RateKey> {
    Ok(RateKey::new(
        &WorkspaceId::parse("w-00")?,
        &PluginId::parse("local.alpha")?,
        method,
    ))
}

// 覆盖：通知 2 秒内合并但仍计入总量，超过每分钟 15 次拒绝且仅首次标记日志。
#[test]
fn notify_merges_within_interval_and_caps_per_minute() -> anyhow::Result<()> {
    let key = sample_key("notify")?;
    let mut limiter = RateLimiter::new();
    assert_eq!(
        limiter.check(key.clone(), 1_000, notify_rule()),
        RateDecision::Allow
    );
    assert_eq!(
        limiter.check(key.clone(), 2_000, notify_rule()),
        RateDecision::Merge
    );
    // 超过 2 秒后再次放行
    assert_eq!(
        limiter.check(key.clone(), 3_001, notify_rule()),
        RateDecision::Allow
    );
    // 已收到 3 次；再发 12 次（共 15 次）都在窗口内
    for index in 0..12 {
        let decision = limiter.check(key.clone(), 3_002 + index, notify_rule());
        assert_eq!(decision, RateDecision::Merge);
    }
    // 第 16 次超限拒绝，窗口内首次拒绝标记为 true
    assert_eq!(
        limiter.check(key.clone(), 3_100, notify_rule()),
        RateDecision::RateLimited {
            first_in_window: true
        }
    );
    // 同一窗口再次拒绝不重复记日志
    assert_eq!(
        limiter.check(key.clone(), 3_200, notify_rule()),
        RateDecision::RateLimited {
            first_in_window: false
        }
    );
    // 窗口重置后恢复放行与首次拒绝标记
    assert_eq!(
        limiter.check(key.clone(), 61_001, notify_rule()),
        RateDecision::Allow
    );
    Ok(())
}

// 覆盖：确认 500 毫秒内直接拒绝，且窗口上限 30 次。
#[test]
fn confirm_rejects_within_interval_and_caps_per_minute() -> anyhow::Result<()> {
    let key = sample_key("confirm")?;
    let mut limiter = RateLimiter::new();
    assert_eq!(
        limiter.check(key.clone(), 1_000, confirm_rule()),
        RateDecision::Allow
    );
    assert_eq!(
        limiter.check(key.clone(), 1_200, confirm_rule()),
        RateDecision::RateLimited {
            first_in_window: true
        }
    );
    assert_eq!(
        limiter.check(key.clone(), 1_300, confirm_rule()),
        RateDecision::RateLimited {
            first_in_window: false
        }
    );
    assert_eq!(
        limiter.check(key.clone(), 1_500, confirm_rule()),
        RateDecision::Allow
    );

    // 已放行 4 次；以 600ms 间隔再发 26 次凑满 30 次，第 31 次超限
    let mut now = 2_100;
    for _ in 0..26 {
        assert_eq!(
            limiter.check(key.clone(), now, confirm_rule()),
            RateDecision::Allow
        );
        now += 600;
    }
    // 此时仍在同一分钟窗口内；此前节流拒绝已记过日志，不再重复标记首次
    assert_eq!(
        limiter.check(key.clone(), now, confirm_rule()),
        RateDecision::RateLimited {
            first_in_window: false
        }
    );
    Ok(())
}

// 覆盖：不同方法互不影响；实例清理移除该实例的全部限流记录。
#[test]
fn separates_methods_and_clears_instance() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.alpha")?;
    let notify = RateKey::new(&workspace_id, &plugin_id, "notify");
    let confirm = RateKey::new(&workspace_id, &plugin_id, "confirm");
    let mut limiter = RateLimiter::new();
    assert_eq!(
        limiter.check(notify.clone(), 1_000, notify_rule()),
        RateDecision::Allow
    );
    assert_eq!(
        limiter.check(confirm.clone(), 1_000, confirm_rule()),
        RateDecision::Allow
    );

    limiter.clear_instance(&workspace_id, &plugin_id);
    // 清理后同一时间再次调用视为首次请求
    assert_eq!(
        limiter.check(notify, 1_100, notify_rule()),
        RateDecision::Allow
    );
    assert_eq!(
        limiter.check(confirm, 1_100, confirm_rule()),
        RateDecision::Allow
    );
    Ok(())
}
