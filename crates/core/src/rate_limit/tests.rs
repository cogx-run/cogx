// 限流器（合并、拒绝、窗口计数与实例清理）的单元测试。

use super::CONFIRM_RULE;
use super::NOTIFY_RULE;
use super::RateDecision;
use super::RateKey;
use super::RateLimiter;
use crate::contract::PluginId;
use crate::contract::WorkspaceId;

// 使用 core 统一规则常量，测试即校验线上规则本身。
fn notify_rule() -> super::RateRule {
    NOTIFY_RULE
}

// 使用 core 统一规则常量，测试即校验线上规则本身。
fn confirm_rule() -> super::RateRule {
    CONFIRM_RULE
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

// 覆盖：emit 一秒最多 100 次，不节流，第 101 次直接拒绝并仅首次标记日志。
#[test]
fn emit_rejects_over_100_per_second() -> anyhow::Result<()> {
    let key = sample_key("emit")?;
    let mut limiter = RateLimiter::new();
    for index in 0..100 {
        assert_eq!(
            limiter.check(key.clone(), 1_000 + index, super::EMIT_RULE),
            RateDecision::Allow
        );
    }
    assert_eq!(
        limiter.check(key.clone(), 1_500, super::EMIT_RULE),
        RateDecision::RateLimited {
            first_in_window: true
        }
    );
    assert_eq!(
        limiter.check(key.clone(), 1_600, super::EMIT_RULE),
        RateDecision::RateLimited {
            first_in_window: false
        }
    );
    assert_eq!(
        limiter.check(key.clone(), 2_100, super::EMIT_RULE),
        RateDecision::Allow
    );
    Ok(())
}

// 覆盖：授权提示 2 秒内合并（返回成功不再弹），一分钟最多 10 次。
#[test]
fn auth_request_merges_within_interval_and_caps_per_minute() -> anyhow::Result<()> {
    let key = sample_key("requestAuth")?;
    let mut limiter = RateLimiter::new();
    assert_eq!(
        limiter.check(key.clone(), 1_000, super::AUTH_REQUEST_RULE),
        RateDecision::Allow
    );
    assert_eq!(
        limiter.check(key.clone(), 2_000, super::AUTH_REQUEST_RULE),
        RateDecision::Merge
    );
    let mut now = 3_001;
    for _ in 0..8 {
        assert_eq!(
            limiter.check(key.clone(), now, super::AUTH_REQUEST_RULE),
            RateDecision::Allow
        );
        now += 2_001;
    }
    // 第 10 次已放行；第 11 次在同一分钟窗口内超限
    assert_eq!(
        limiter.check(key.clone(), 30_000, super::AUTH_REQUEST_RULE),
        RateDecision::RateLimited {
            first_in_window: true
        }
    );
    Ok(())
}

// 覆盖：分发入口按方法名查到的规则表只覆盖高风险方法，普通读写方法不限流。
#[test]
fn method_table_covers_high_risk_methods_only() {
    assert!(super::method_rate_limit("notify").is_some());
    assert_eq!(
        super::method_rate_limit("events.emit").map(|item| item.key),
        Some("emit")
    );
    assert!(super::method_rate_limit("storage.read").is_none());
    assert!(super::method_rate_limit("workspace.write").is_none());
    assert!(super::method_rate_limit("timer.every").is_none());
    assert!(super::method_rate_limit("plugin.exit").is_none());
}
