use super::drain_window_requests;
use super::recv_window_request;
use crate::common;
use crate::common::TempEnv;
use crate::common::connect_ws;
use crate::common::fetch_plugin_token;
use crate::common::read_system_logs;
use crate::common::recv_json;
use crate::common::recv_response;
use crate::common::recv_wire;
use crate::common::request;
use crate::common::send_request;
use cogx_core::contract::FrameKind;
use cogx_tauri::window::WindowRequest;
use serde_json::json;
use std::time::Duration;

// 覆盖：notify 合并/点击推送/限流日志与 confirm 应答、取消及实例结束自动取消。
#[tokio::test]
async fn notify_and_confirm_flow_and_rate_limit() -> anyhow::Result<()> {
    let env = TempEnv::create("notify-confirm")?;
    env.add_plugin("alpha", common::PLUGIN_INDEX)?;
    let (server, mut window_rx) = env.start_with_windows(5).await?;
    let port = server.port;
    drain_window_requests(&mut window_rx);
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let plugin_token = fetch_plugin_token(port, "alpha").await?;
    let mut host = connect_ws(port, &host_host).await?;
    let mut plugin = connect_ws(port, &host_host).await?;

    // 订阅 notify-click 并顺带把插件连接挂到实例上；保留事件不可被插件 emit
    let subscribed = request(
        &mut plugin,
        1,
        &plugin_token,
        "events.on",
        json!({ "id": 1, "callback_id": 1, "events": ["notify-click"] }),
    )
    .await?;
    assert_eq!(subscribed["ok"], true);
    let reserved_emit = request(
        &mut plugin,
        2,
        &plugin_token,
        "events.emit",
        json!({ "event": "notify-click", "data": {} }),
    )
    .await?;
    assert_eq!(reserved_emit["ok"], false);
    assert_eq!(reserved_emit["error"]["code"], "INVALID_ARGUMENT");

    // 第一次通知：创建通知卡窗
    let notify_first = request(
        &mut plugin,
        3,
        &plugin_token,
        "notify",
        json!({ "title": "番茄时钟", "body": "专注达成，休息一下", "data": { "round": 4 } }),
    )
    .await?;
    assert_eq!(notify_first["ok"], true);
    let notification_id = match recv_window_request(&mut window_rx).await? {
        WindowRequest::OpenNotification {
            notification_id,
            workspace_id,
            plugin_id,
            title,
            body,
            source_label,
            host_kind: _,
        } => {
            assert_eq!(workspace_id.as_str(), "w-00");
            assert_eq!(plugin_id.as_str(), "local.alpha");
            assert_eq!(title, "番茄时钟");
            assert_eq!(body, "专注达成，休息一下");
            assert!(source_label.contains("w-00") || source_label.contains("test"));
            assert!(source_label.contains("local.alpha"));
            notification_id
        }
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    };

    // 2 秒内再次通知：合并返回成功，不再创建新窗口
    let notify_second = request(
        &mut plugin,
        4,
        &plugin_token,
        "notify",
        json!({ "title": "合并通知", "body": "不应显示", "data": {} }),
    )
    .await?;
    assert_eq!(notify_second["ok"], true);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(window_rx.try_recv().is_err());

    // 点击通知：关闭窗口、聚焦插件并向插件推送 notify-click 原始 data
    let clicked = request(
        &mut host,
        1,
        &host_token,
        "dialog.resolve",
        json!({ "kind": "notify", "notification_id": notification_id, "action": "click" }),
    )
    .await?;
    assert_eq!(clicked["ok"], true);
    let (kind, push, _payload) = recv_wire(&mut plugin).await?;
    assert_eq!(kind, FrameKind::Push);
    assert_eq!(push["event"], "notify-click");
    assert_eq!(push["data"], json!({ "round": 4 }));
    let close_request = recv_window_request(&mut window_rx).await?;
    assert!(matches!(
        close_request,
        WindowRequest::CloseNotification { .. }
    ));
    let focus_request = recv_window_request(&mut window_rx).await?;
    assert!(matches!(focus_request, WindowRequest::FocusPlugin { .. }));

    // 通知限流：继续调用到窗口总量 15 次后，下一次返回 RATE_LIMITED
    let mut next_id = 5u64;
    for _ in 0..13 {
        let response = request(
            &mut plugin,
            next_id,
            &plugin_token,
            "notify",
            json!({ "title": "t", "body": "b" }),
        )
        .await?;
        assert_eq!(response["ok"], true);
        next_id += 1;
    }
    let limited = request(
        &mut plugin,
        next_id,
        &plugin_token,
        "notify",
        json!({ "title": "t", "body": "b" }),
    )
    .await?;
    assert_eq!(limited["ok"], false);
    assert_eq!(limited["error"]["code"], "RATE_LIMITED");
    next_id += 1;
    // 限流拒绝按窗口聚合记一条日志
    let logs = read_system_logs(&env.logs)?;
    let mut rate_log_found = false;
    for record in &logs {
        if record["event"] == "plugin.rate_limit"
            && record["result"] == "RATE_LIMITED"
            && record["plugin_id"] == "local.alpha"
        {
            let message = record["message"].as_str().unwrap_or("");
            if message.contains("method=notify") {
                rate_log_found = true;
            }
        }
    }
    assert!(rate_log_found, "rate limit aggregated log missing");
    // 首次超限同时向控制中心推一次提示，用于界面给出禁用按钮
    let mut alert_found = false;
    for _ in 0..6 {
        let push = recv_json(&mut host).await?;
        if push["event"] == "plugin-rate-limit"
            && push["sender"] == "CogX"
            && push["data"]["workspace_id"] == "w-00"
            && push["data"]["plugin_id"] == "local.alpha"
        {
            alert_found = true;
            break;
        }
    }
    assert!(alert_found, "rate limit alert push missing");

    // confirm：挂起等待，宿主应答后返回 confirmed = true
    send_request(
        &mut plugin,
        next_id,
        &plugin_token,
        "confirm",
        json!({
            "title": "删除记录",
            "message": "确定删除这条记录吗？",
            "confirm_text": "删除",
            "cancel_text": "取消"
        }),
    )
    .await?;
    let confirm_request_id = match recv_window_request(&mut window_rx).await? {
        WindowRequest::OpenConfirm {
            request_id,
            title,
            message,
            confirm_text,
            cancel_text,
            source_label,
            ..
        } => {
            assert_eq!(title, "删除记录");
            assert_eq!(message, "确定删除这条记录吗？");
            assert_eq!(confirm_text, "删除");
            assert_eq!(cancel_text, "取消");
            assert!(source_label.contains("local.alpha"));
            request_id
        }
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    };
    let responded = request(
        &mut host,
        2,
        &host_token,
        "dialog.resolve",
        json!({ "kind": "confirm", "request_id": confirm_request_id, "confirmed": true }),
    )
    .await?;
    assert_eq!(responded["result"]["resolved"], true);
    let (confirm_response, _pushes) = recv_response(&mut plugin, next_id).await?;
    assert_eq!(confirm_response["ok"], true);
    assert_eq!(confirm_response["result"]["confirmed"], true);
    let close_confirm = recv_window_request(&mut window_rx).await?;
    assert!(matches!(close_confirm, WindowRequest::CloseConfirm { .. }));
    next_id += 1;

    // 等待超过 500ms 节流间隔后发起第二次确认，应答 false
    tokio::time::sleep(Duration::from_millis(550)).await;
    send_request(
        &mut plugin,
        next_id,
        &plugin_token,
        "confirm",
        json!({ "title": "取消测试", "message": "点取消" }),
    )
    .await?;
    let second_confirm_id = match recv_window_request(&mut window_rx).await? {
        WindowRequest::OpenConfirm { request_id, .. } => request_id,
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    };
    let responded_false = request(
        &mut host,
        3,
        &host_token,
        "dialog.resolve",
        json!({ "kind": "confirm", "request_id": second_confirm_id, "confirmed": false }),
    )
    .await?;
    assert_eq!(responded_false["result"]["resolved"], true);
    let (cancel_response, _pushes) = recv_response(&mut plugin, next_id).await?;
    assert_eq!(cancel_response["result"]["confirmed"], false);
    let _close_confirm = recv_window_request(&mut window_rx).await?;
    next_id += 1;

    // 第三次确认挂起期间关闭插件：按取消返回并请求关闭确认窗
    tokio::time::sleep(Duration::from_millis(550)).await;
    send_request(
        &mut plugin,
        next_id,
        &plugin_token,
        "confirm",
        json!({ "title": "实例结束", "message": "插件被关闭" }),
    )
    .await?;
    let third_confirm_id = match recv_window_request(&mut window_rx).await? {
        WindowRequest::OpenConfirm { request_id, .. } => request_id,
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    };
    tokio::time::sleep(Duration::from_millis(50)).await;
    let closed = request(
        &mut host,
        4,
        &host_token,
        "plugin.close",
        json!({ "workspace_id": "w-00", "plugin_id": "local.alpha" }),
    )
    .await?;
    assert_eq!(closed["ok"], true);
    let (third_response, _pushes) = recv_response(&mut plugin, next_id).await?;
    assert_eq!(third_response["ok"], true);
    assert_eq!(third_response["result"]["confirmed"], false);
    let close_third = recv_window_request(&mut window_rx).await?;
    match close_third {
        WindowRequest::CloseConfirm { request_id } => {
            assert_eq!(request_id, third_confirm_id);
        }
        other => return Err(anyhow::anyhow!("unexpected window request: {other:?}")),
    }
    Ok(())
}
