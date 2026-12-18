// 定时器集成测试：覆盖宿主计时推送、取消、after/at 行为、参数校验与连接断开清理。

mod common;

use std::time::Duration;

use anyhow::Context;
use cogx_core::contract::FrameKind;
use cogx_core::time::now_unix_ms;
use common::TempEnv;
use common::connect_ws;
use common::fetch_plugin_token;
use common::recv_wire;
use common::request;
use serde_json::Value;
use serde_json::json;
use tokio::time::timeout;

/// 等待下一条 `_cogx_timer` 推送帧；超时返回 None。
async fn recv_timer_push(
    ws: &mut common::WsStream,
    wait: Duration,
) -> anyhow::Result<Option<Value>> {
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return Ok(None);
        }
        let incoming = match timeout(remaining, recv_wire(ws)).await {
            Ok(Ok(value)) => value,
            Ok(Err(error)) => return Err(error),
            Err(_) => return Ok(None),
        };
        let (kind, frame, _payload) = incoming;
        if kind == FrameKind::Push && frame["event"] == "_cogx_timer" {
            return Ok(Some(frame));
        }
    }
}

// 覆盖：every 周期触发、取消后不再推送；after 单次触发；at 过去时刻立刻触发；非法参数被拒。
#[tokio::test]
async fn timer_every_after_at_and_clear_work_end_to_end() -> anyhow::Result<()> {
    let env = TempEnv::create("timer-api")?;
    env.add_plugin("clock", common::PLUGIN_INDEX)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let plugin_token = fetch_plugin_token(port, "clock").await?;
    let mut plugin = connect_ws(port, &host_host).await?;

    // 1. every：收到首次回调后取消，随后不再收到
    let registered = request(
        &mut plugin,
        1,
        &plugin_token,
        "timer.every",
        json!({ "id": 1, "ms": 100 }),
    )
    .await?;
    assert_eq!(registered["ok"], true);
    assert_eq!(registered["result"]["id"], 1);
    let fire = recv_timer_push(&mut plugin, Duration::from_secs(2))
        .await?
        .context("every callback missing")?;
    assert_eq!(fire["data"]["id"], 1);
    assert_eq!(fire["data"]["missed"], 0);
    assert!(fire["data"]["elapsed"].as_u64().unwrap_or(0) >= 90);
    assert!(fire["data"]["now"].as_i64().unwrap_or(0) > 0);

    let cleared = request(
        &mut plugin,
        2,
        &plugin_token,
        "timer.clear",
        json!({ "id": 1 }),
    )
    .await?;
    assert_eq!(cleared["ok"], true);
    // 下一次到期点远在 100ms 后，清除后等待窗口内不应再有该 id 的推送
    let quiet = recv_timer_push(&mut plugin, Duration::from_millis(150)).await?;
    if let Some(frame) = quiet {
        assert_ne!(frame["data"]["id"], 1, "cleared timer fired again");
    }

    // 2. after：触发一次后自动失效
    let after = request(
        &mut plugin,
        3,
        &plugin_token,
        "timer.after",
        json!({ "id": 2, "ms": 40 }),
    )
    .await?;
    assert_eq!(after["ok"], true);
    let after_fire = recv_timer_push(&mut plugin, Duration::from_secs(2))
        .await?
        .context("after callback missing")?;
    assert_eq!(after_fire["data"]["id"], 2);
    assert_eq!(after_fire["data"]["missed"], 0);
    assert!(after_fire["data"]["elapsed"].as_u64().unwrap_or(0) >= 30);
    let repeat = recv_timer_push(&mut plugin, Duration::from_millis(120)).await?;
    assert!(
        repeat.is_none()
            || repeat
                .as_ref()
                .map(|f| f["data"]["id"] != 2)
                .unwrap_or(true),
        "after timer should fire only once"
    );

    // 3. at：传入已过去的时刻立刻触发
    let past_time = now_unix_ms() - 5000;
    let alarm = request(
        &mut plugin,
        4,
        &plugin_token,
        "timer.at",
        json!({ "id": 3, "time": past_time }),
    )
    .await?;
    assert_eq!(alarm["ok"], true);
    let at_fire = recv_timer_push(&mut plugin, Duration::from_secs(2))
        .await?
        .context("at callback missing")?;
    assert_eq!(at_fire["data"]["id"], 3);
    assert_eq!(at_fire["data"]["missed"], 0);
    // 过去时刻立刻触发，elapsed 是距注册时刻的毫秒数（接近 0）
    assert!(at_fire["data"]["elapsed"].as_u64().unwrap_or(u64::MAX) < 1000);

    // 4. 参数校验与幂等取消
    let bad_ms = request(
        &mut plugin,
        5,
        &plugin_token,
        "timer.every",
        json!({ "id": 4, "ms": 0 }),
    )
    .await?;
    assert_eq!(bad_ms["error"]["code"], "INVALID_ARGUMENT");
    let bad_time = request(
        &mut plugin,
        6,
        &plugin_token,
        "timer.at",
        json!({ "id": 5, "time": 0 }),
    )
    .await?;
    assert_eq!(bad_time["error"]["code"], "INVALID_ARGUMENT");
    let idempotent = request(
        &mut plugin,
        7,
        &plugin_token,
        "timer.clear",
        json!({ "id": 999 }),
    )
    .await?;
    assert_eq!(idempotent["ok"], true);
    Ok(())
}

// 覆盖：页面连接断开后该连接的定时器被清理，重连不会收到旧页面的回调。
#[tokio::test]
async fn closing_connection_invalidates_page_timers() -> anyhow::Result<()> {
    let env = TempEnv::create("timer-disconnect")?;
    env.add_plugin("clock", common::PLUGIN_INDEX)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let plugin_token = fetch_plugin_token(port, "clock").await?;
    let mut first = connect_ws(port, &host_host).await?;
    let registered = request(
        &mut first,
        1,
        &plugin_token,
        "timer.every",
        json!({ "id": 1, "ms": 30 }),
    )
    .await?;
    assert_eq!(registered["ok"], true);
    let first_fire = recv_timer_push(&mut first, Duration::from_secs(2))
        .await?
        .context("first timer callback missing")?;
    assert_eq!(first_fire["data"]["id"], 1);

    // 断开旧页面连接，等待宿主完成清理后重连同一实例
    drop(first);
    tokio::time::sleep(Duration::from_millis(120)).await;
    let mut second = connect_ws(port, &host_host).await?;
    let leftover = timeout(Duration::from_millis(200), async {
        loop {
            let (kind, frame, _) = recv_wire(&mut second).await?;
            if kind == FrameKind::Push && frame["event"] == "_cogx_timer" {
                return Ok::<Option<Value>, anyhow::Error>(Some(frame));
            }
        }
    })
    .await;
    match leftover {
        Ok(Ok(value)) => {
            assert!(
                value.is_none(),
                "old page timer leaked to new connection: {value:?}"
            );
        }
        Ok(Err(error)) => return Err(error),
        Err(_) => {
            // 超时表示没有任何推送，符合预期
        }
    }
    Ok(())
}
