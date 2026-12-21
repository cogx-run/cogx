// 状态模块单元测试子模块。

use super::create_state;
use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::WorkspaceId;
use futures_util::StreamExt;
use std::fs;

// 覆盖：出网 fetch 并发闸门限制单实例并发并允许释放后继续获取。
#[tokio::test]
async fn fetch_gate_limits_plugin_concurrency_and_releases_permits() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-fetch-gate")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = cogx_core::contract::PluginId::parse("local.net")?;
    let mut permits = Vec::new();
    for _ in 0..8 {
        permits.push(
            state
                .acquire_fetch_permit(&workspace_id, &plugin_id)
                .await?,
        );
    }
    // 第 9 个请求进入排队，超时说明被单实例并发上限挡住
    let blocked = tokio::time::timeout(
        std::time::Duration::from_millis(30),
        state.acquire_fetch_permit(&workspace_id, &plugin_id),
    )
    .await;
    assert!(blocked.is_err());
    // 释放一个名额后排队请求可以获得许可
    permits.pop();
    let next = tokio::time::timeout(
        std::time::Duration::from_millis(200),
        state.acquire_fetch_permit(&workspace_id, &plugin_id),
    )
    .await??;
    drop(next);
    drop(permits);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：单实例排队超过 32 时立即返回 RATE_LIMITED，不无限堆积。
#[tokio::test]
async fn fetch_gate_rejects_queue_beyond_limit() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-fetch-queue")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = cogx_core::contract::PluginId::parse("local.net")?;
    let mut permits = Vec::new();
    for _ in 0..8 {
        permits.push(
            state
                .acquire_fetch_permit(&workspace_id, &plugin_id)
                .await?,
        );
    }
    // 先让 32 个排队请求全部进入信号量等待队列
    let mut waiters = futures_util::stream::FuturesUnordered::new();
    for _ in 0..32 {
        waiters.push(state.acquire_fetch_permit(&workspace_id, &plugin_id));
    }
    let mut next_waiter = Box::pin(waiters.next());
    tokio::select! {
        _ = tokio::time::sleep(std::time::Duration::from_millis(20)) => {}
        _ = &mut next_waiter => {
            return Err(anyhow::anyhow!("queued fetch permit should stay blocked"));
        }
    }
    let rejected = state.acquire_fetch_permit(&workspace_id, &plugin_id).await;
    match rejected {
        Ok(_) => return Err(anyhow::anyhow!("33rd queued fetch should be rejected")),
        Err(error) => {
            let cogx = match error.downcast::<CogxError>() {
                Ok(value) => value,
                Err(_) => return Err(anyhow::anyhow!("expected CogxError")),
            };
            assert_eq!(cogx.code, ErrorCode::RateLimited);
            assert!(cogx.message.contains("fetch queue is full"));
        }
    }
    drop(permits);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：全局并发达到 64 后，新插件请求返回 RATE_LIMITED。
#[tokio::test]
async fn fetch_gate_rejects_requests_beyond_global_limit() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-fetch-global")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let mut permits = Vec::new();
    for plugin_index in 0..8 {
        let plugin_id = cogx_core::contract::PluginId::parse(&format!("local.net-{plugin_index}"))?;
        for _ in 0..8 {
            permits.push(
                state
                    .acquire_fetch_permit(&workspace_id, &plugin_id)
                    .await?,
            );
        }
    }
    let ninth = cogx_core::contract::PluginId::parse("local.net-8")?;
    let rejected = state.acquire_fetch_permit(&workspace_id, &ninth).await;
    match rejected {
        Ok(_) => {
            return Err(anyhow::anyhow!(
                "request beyond global fetch limit should be rejected"
            ));
        }
        Err(error) => {
            let cogx = match error.downcast::<CogxError>() {
                Ok(value) => value,
                Err(_) => return Err(anyhow::anyhow!("expected CogxError")),
            };
            assert_eq!(cogx.code, ErrorCode::RateLimited);
            assert!(cogx.message.contains("global"));
        }
    }
    drop(permits);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：fetch 限流拒绝日志按 60 秒窗口聚合，首次记录、窗口内抑制、过期恢复、实例结束清理。
#[test]
fn fetch_rate_limit_log_aggregates_within_window() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-fetch-rate-log")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = cogx_core::contract::PluginId::parse("local.net")?;
    assert!(state.claim_fetch_rate_limit_log(&workspace_id, &plugin_id, 1_000));
    assert!(!state.claim_fetch_rate_limit_log(&workspace_id, &plugin_id, 1_500));
    assert!(!state.claim_fetch_rate_limit_log(&workspace_id, &plugin_id, 60_999));
    assert!(state.claim_fetch_rate_limit_log(&workspace_id, &plugin_id, 61_000));
    // 实例结束清理窗口后重新记录
    state.release_fetch_limit(&workspace_id, &plugin_id);
    assert!(state.claim_fetch_rate_limit_log(&workspace_id, &plugin_id, 61_500));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：实例结束移除闸门记录后，同名插件可重新获得完整并发名额。
#[tokio::test]
async fn fetch_gate_release_removes_plugin_record() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-fetch-release")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = cogx_core::contract::PluginId::parse("local.net")?;
    let mut old_permits = Vec::new();
    for _ in 0..8 {
        old_permits.push(
            state
                .acquire_fetch_permit(&workspace_id, &plugin_id)
                .await?,
        );
    }
    state.release_fetch_limit(&workspace_id, &plugin_id);
    let fresh = tokio::time::timeout(std::time::Duration::from_millis(200), async {
        let mut permits = Vec::new();
        for _ in 0..8 {
            permits.push(
                state
                    .acquire_fetch_permit(&workspace_id, &plugin_id)
                    .await?,
            );
        }
        Ok::<_, anyhow::Error>(permits)
    })
    .await??;
    drop(fresh);
    drop(old_permits);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
