// WebSocket 集成测试：覆盖鉴权、内部握手、事件订阅/广播、目标解析与日志。

mod common;
use anyhow::Context;
use cogx_core::contract::FrameKind;
use cogx_core::contract::encode_frame;
use common::PLUGIN_INDEX;
use common::TempEnv;
use common::connect_ws;
use common::count_log_records;
use common::extract_bootstrap;
use common::fetch_plugin_token;
use common::has_log_record;
use common::http_request;
use common::read_startup_logs;
use common::read_system_logs;
use common::recv_json;
use common::recv_response;
use common::recv_wire;
use common::request;
use common::request_with_binary_payload;
use common::send_request;
use common::send_request_binary;
use common::send_wire;
use futures_util::SinkExt;
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;

// 覆盖：令牌鉴权、ready/page_ready、事件 on/off/emit、定向目标、日志与限制。
#[tokio::test]
async fn ws_auth_ready_events_off_targets_and_logs() -> anyhow::Result<()> {
    let env = TempEnv::create("ws")?;
    env.add_plugin("alpha", PLUGIN_INDEX)?;
    env.add_plugin("beta", PLUGIN_INDEX)?;
    let server = env.start().await?;
    let port = server.port;
    let alpha_host = format!("alpha.local.w-00.localhost:{port}");
    let beta_host = format!("beta.local.w-00.localhost:{port}");
    let host_host = format!("cogx.localhost:{port}");

    let alpha_page = http_request(port, "GET", Some(&alpha_host), "/", &[]).await?;
    let alpha_bootstrap = extract_bootstrap(&alpha_page.body_text()?)?;
    let alpha_token = alpha_bootstrap["token"]
        .as_str()
        .context("alpha token")?
        .to_string();
    let host_page = http_request(port, "GET", Some(&host_host), "/index.html", &[]).await?;
    let host_bootstrap = extract_bootstrap(&host_page.body_text()?)?;
    let host_token = host_bootstrap["token"]
        .as_str()
        .context("host token")?
        .to_string();

    // 令牌准备阶段记录 token_ready 启动日志
    let startup_records = read_startup_logs(&env.logs)?;
    assert!(has_log_record(
        &startup_records,
        "local.alpha",
        "token_ready"
    ));

    let mut alpha = connect_ws(port, &host_host).await?;
    let mut beta = connect_ws(port, &host_host).await?;

    // 缺少令牌与伪造令牌都被拒
    let response = request(&mut alpha, 1, "", "internal.ready", json!({})).await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "PERMISSION_DENIED");
    let forged = "f".repeat(32);
    let response = request(&mut alpha, 2, &forged, "internal.ready", json!({})).await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "PERMISSION_DENIED");
    let response = request(&mut alpha, 3, "bad-token", "internal.ready", json!({})).await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "PERMISSION_DENIED");

    // 鉴权失败记入系统日志
    let system_records = read_system_logs(&env.logs)?;
    let mut found_auth_error = false;
    for record in &system_records {
        if record["event"] == "ws.auth" && record["result"] == "PERMISSION_DENIED" {
            found_auth_error = true;
        }
    }
    assert!(found_auth_error);

    // 宿主令牌可达 WS，但批次 1 没有宿主方法
    let mut host_ws = connect_ws(port, &host_host).await?;
    let response = request(
        &mut host_ws,
        1,
        &host_token,
        "events.emit",
        json!({ "event": "x" }),
    )
    .await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "NOT_SUPPORTED");
    assert!(response["error"].get("action_url").is_none());

    // 内部 ready 握手：实例由 loading 转 ready 并记日志；alpha ready 后才批量启动 beta
    let response = request(&mut alpha, 4, &alpha_token, "internal.ready", json!({})).await?;
    assert_eq!(response["ok"], true);
    let beta_page = http_request(port, "GET", Some(&beta_host), "/", &[]).await?;
    let beta_bootstrap = extract_bootstrap(&beta_page.body_text()?)?;
    let beta_token = beta_bootstrap["token"]
        .as_str()
        .context("beta token")?
        .to_string();
    let startup_records = read_startup_logs(&env.logs)?;
    assert!(has_log_record(
        &startup_records,
        "local.beta",
        "token_ready"
    ));
    let response = request(&mut beta, 1, &beta_token, "internal.ready", json!({})).await?;
    assert_eq!(response["ok"], true);
    let records = read_startup_logs(&env.logs)?;
    assert!(has_log_record(&records, "local.alpha", "plugin_api_ready"));
    assert!(has_log_record(&records, "local.beta", "plugin_api_ready"));

    // 两边订阅同一事件
    let response = request(
        &mut alpha,
        5,
        &alpha_token,
        "events.on",
        json!({ "id": 1, "callback_id": 1, "events": ["Ping-Event"] }),
    )
    .await?;
    assert_eq!(response["ok"], true);
    assert_eq!(response["result"]["id"], 1);
    let response = request(
        &mut beta,
        2,
        &beta_token,
        "events.on",
        json!({ "id": 1, "callback_id": 1, "events": ["ping-event"] }),
    )
    .await?;
    assert_eq!(response["ok"], true);

    // beta 广播：alpha 与 beta 都收到推送，sender 由宿主填充
    send_request(
        &mut beta,
        3,
        &beta_token,
        "events.emit",
        json!({ "event": "Ping-Event", "data": { "n": 42 } }),
    )
    .await?;
    let (response, beta_pushes) = recv_response(&mut beta, 3).await?;
    assert_eq!(response["ok"], true);
    assert_eq!(beta_pushes.len(), 1);
    assert_eq!(beta_pushes[0]["event"], "ping-event");
    assert_eq!(beta_pushes[0]["sender"], "local.beta");
    assert_eq!(beta_pushes[0]["data"]["n"], 42);
    let alpha_push = recv_json(&mut alpha).await?;
    assert_eq!(alpha_push["event"], "ping-event");
    assert_eq!(alpha_push["sender"], "local.beta");
    assert_eq!(alpha_push["data"]["n"], 42);

    // off 之后不再收到推送
    let response = request(
        &mut alpha,
        6,
        &alpha_token,
        "events.off",
        json!({ "id": 1 }),
    )
    .await?;
    assert_eq!(response["ok"], true);
    let response = request(
        &mut alpha,
        7,
        &alpha_token,
        "events.off",
        json!({ "id": 1 }),
    )
    .await?;
    assert_eq!(response["ok"], true);
    send_request(
        &mut beta,
        4,
        &beta_token,
        "events.emit",
        json!({ "event": "ping-event", "data": { "n": 7 } }),
    )
    .await?;
    let (response, beta_pushes) = recv_response(&mut beta, 4).await?;
    assert_eq!(response["ok"], true);
    assert_eq!(beta_pushes.len(), 1);
    // alpha 下一条消息应是 page_ready 的响应而不是推送
    let response = request(
        &mut alpha,
        8,
        &alpha_token,
        "internal.page_ready",
        json!({}),
    )
    .await?;
    assert_eq!(response["id"], 8);
    assert_eq!(response["ok"], true);
    // 多页面导航再次上报 page_ready：接口成功但启动阶段日志只记一次
    let response = request(
        &mut alpha,
        9,
        &alpha_token,
        "internal.page_ready",
        json!({}),
    )
    .await?;
    assert_eq!(response["ok"], true);
    let records = read_startup_logs(&env.logs)?;
    assert!(has_log_record(&records, "local.alpha", "page_ready"));
    assert_eq!(count_log_records(&records, "local.alpha", "page_ready"), 1);

    // 定向发送成功：alpha 重新订阅后只收到定向事件，beta 不会收到
    let response = request(
        &mut alpha,
        10,
        &alpha_token,
        "events.on",
        json!({ "id": 2, "callback_id": 2, "events": ["direct"] }),
    )
    .await?;
    assert_eq!(response["ok"], true);
    send_request(
        &mut beta,
        8,
        &beta_token,
        "events.emit",
        json!({ "event": "direct", "targets": ["alpha"], "data": { "n": 1 } }),
    )
    .await?;
    let (response, beta_pushes) = recv_response(&mut beta, 8).await?;
    assert_eq!(response["ok"], true);
    assert!(beta_pushes.is_empty());
    let alpha_push = recv_json(&mut alpha).await?;
    assert_eq!(alpha_push["event"], "direct");
    assert_eq!(alpha_push["sender"], "local.beta");
    assert_eq!(alpha_push["data"]["n"], 1);

    // 二进制事件：emit 载荷走原始二进制帧，接收端标记 binary=true 并原样拿到字节
    let response = request(
        &mut alpha,
        11,
        &alpha_token,
        "events.on",
        json!({ "id": 3, "callback_id": 3, "events": ["bin-direct"] }),
    )
    .await?;
    assert_eq!(response["ok"], true);
    send_request_binary(
        &mut beta,
        9,
        &beta_token,
        "events.emit",
        json!({ "event": "bin-direct", "data_type": "binary", "targets": ["alpha"] }),
        &[4, 5, 6],
    )
    .await?;
    let (response, beta_pushes) = recv_response(&mut beta, 9).await?;
    assert_eq!(response["ok"], true);
    assert!(beta_pushes.is_empty());
    let (kind, header, payload) = recv_wire(&mut alpha).await?;
    assert_eq!(kind, FrameKind::Push);
    assert_eq!(header["event"], "bin-direct");
    assert_eq!(header["sender"], "local.beta");
    assert_eq!(header["binary"], true);
    assert_eq!(payload, vec![4, 5, 6]);

    // 内部握手与心跳不写审计日志
    let system_records = read_system_logs(&env.logs)?;
    assert!(!system_records.iter().any(|record| {
        record["event"]
            .as_str()
            .map(|event| event.starts_with("internal."))
            .unwrap_or(false)
    }));

    // 定向目标未运行返回 NOT_FOUND
    let response = request(
        &mut beta,
        5,
        &beta_token,
        "events.emit",
        json!({ "event": "sync", "targets": ["ghost"] }),
    )
    .await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "NOT_FOUND");
    let message = response["error"]["message"].as_str().unwrap_or("");
    assert!(message.contains("ghost"));

    // 保留事件不可 emit
    let response = request(
        &mut beta,
        6,
        &beta_token,
        "events.emit",
        json!({ "event": "visibility-change" }),
    )
    .await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "INVALID_ARGUMENT");

    // 超过 1 MB 的载荷返回 TOO_LARGE
    let big = "x".repeat(1024 * 1024 + 1);
    let response = request(
        &mut beta,
        7,
        &beta_token,
        "events.emit",
        json!({ "event": "big", "data": big }),
    )
    .await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "TOO_LARGE");

    // 插件域不允许升级 /__plugin_api/ws（拒绝即可，不返回 101）
    let response = http_request(
        port,
        "GET",
        Some(&alpha_host),
        "/__plugin_api/ws",
        &[
            ("Connection", "Upgrade"),
            ("Upgrade", "websocket"),
            ("Sec-WebSocket-Version", "13"),
            ("Sec-WebSocket-Key", "dGhlIHNhbXBsZSBub25jZQ=="),
        ],
    )
    .await?;
    assert_ne!(response.status, 101);
    assert!(response.status == 400 || response.status == 404);

    // 未登记的方法返回 NOT_SUPPORTED
    let response = request(&mut alpha, 11, &alpha_token, "no.such.method", json!({})).await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "NOT_SUPPORTED");
    Ok(())
}

// 覆盖：文本帧被忽略并记警告，不关闭连接，后续合法请求照常处理。
#[tokio::test]
async fn text_ws_frames_are_ignored_without_closing_connection() -> anyhow::Result<()> {
    let env = TempEnv::create("text-frame")?;
    env.add_plugin("alpha", PLUGIN_INDEX)?;
    let server = env.start().await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let mut ws = connect_ws(port, &host_host).await?;
    ws.send(Message::Text("{}".into())).await?;
    // 连接未断开：后续请求仍能得到正常响应
    let response = request(&mut ws, 1, "", "internal.ready", json!({})).await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "PERMISSION_DENIED");

    let records = read_system_logs(&env.logs)?;
    let mut has_invalid_frame_warn = false;
    for record in &records {
        if record["event"] == "ws.frame"
            && record["result"] == "INVALID_FRAME"
            && record["level"] == "warn"
        {
            has_invalid_frame_warn = true;
        }
    }
    assert!(has_invalid_frame_warn);
    Ok(())
}

// 覆盖：畸形/非请求帧被丢弃并记日志，连接保持可用；非法请求头返回宿主错误。
#[tokio::test]
async fn malformed_binary_frames_are_logged_and_keep_connection_alive() -> anyhow::Result<()> {
    let env = TempEnv::create("bad-frame")?;
    env.add_plugin("alpha", PLUGIN_INDEX)?;
    let server = env.start().await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let token = fetch_plugin_token(port, "alpha").await?;
    let mut ws = connect_ws(port, &host_host).await?;

    // 前缀不足 6 字节：丢弃并记日志
    ws.send(Message::Binary(vec![1, 2, 3].into())).await?;
    // 非请求类型（响应帧）同样丢弃
    send_wire(&mut ws, FrameKind::Response, &json!({ "id": 1 }), &[]).await?;
    // 请求头字段缺失但能识别 id：返回宿主错误 INVALID_ARGUMENT
    let bad_header = encode_frame(FrameKind::Request, r#"{"id":77}"#, &[])?;
    ws.send(Message::Binary(bad_header.into())).await?;
    let (response, _) = recv_response(&mut ws, 77).await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "INVALID_ARGUMENT");
    assert!(response["error"].get("action_url").is_none());

    // 连接未断开，后续合法请求照常处理
    let response = request(&mut ws, 1, &token, "internal.ready", json!({})).await?;
    assert_eq!(response["ok"], true);

    let records = read_system_logs(&env.logs)?;
    let mut invalid_frame_count = 0usize;
    let mut invalid_request_logged = false;
    for record in &records {
        if record["event"] == "ws.frame" && record["result"] == "INVALID_FRAME" {
            invalid_frame_count += 1;
        }
        if record["event"] == "ws.request" && record["result"] == "INVALID_ARGUMENT" {
            invalid_request_logged = true;
        }
    }
    // 同一 60 秒窗口内只落盘首条非法帧日志，第二条被聚合抑制。
    assert_eq!(invalid_frame_count, 1);
    assert!(invalid_request_logged);
    Ok(())
}

// 覆盖：events.emit 二进制与 JSON 的非法组合、载荷超限与未知 data_type 均返回明确错误码。
#[tokio::test]
async fn events_emit_binary_payload_validation_errors() -> anyhow::Result<()> {
    let env = TempEnv::create("emit-binary-errors")?;
    env.add_plugin("alpha", PLUGIN_INDEX)?;
    let server = env.start().await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let token = fetch_plugin_token(port, "alpha").await?;
    let mut ws = connect_ws(port, &host_host).await?;

    // binary 类型同时携带 JSON data 被拒
    let (response, _) = request_with_binary_payload(
        &mut ws,
        1,
        &token,
        "events.emit",
        json!({ "event": "bin", "data_type": "binary", "data": { "x": 1 } }),
        &[1],
    )
    .await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "INVALID_ARGUMENT");
    assert!(
        response["error"]["message"]
            .as_str()
            .unwrap_or("")
            .contains("must not carry json data")
    );

    // json 类型携带二进制载荷被拒
    let (response, _) = request_with_binary_payload(
        &mut ws,
        2,
        &token,
        "events.emit",
        json!({ "event": "json-with-bytes", "data": { "x": 1 } }),
        &[1],
    )
    .await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "INVALID_ARGUMENT");
    assert!(
        response["error"]["message"]
            .as_str()
            .unwrap_or("")
            .contains("must not carry binary payload")
    );

    // 二进制载荷超过 1 MB 返回 TOO_LARGE
    let oversized = vec![0u8; 1024 * 1024 + 1];
    let (response, _) = request_with_binary_payload(
        &mut ws,
        3,
        &token,
        "events.emit",
        json!({ "event": "too-big", "data_type": "binary" }),
        &oversized,
    )
    .await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "TOO_LARGE");

    // 未知 data_type 返回 INVALID_ARGUMENT
    let response = request(
        &mut ws,
        4,
        &token,
        "events.emit",
        json!({ "event": "weird", "data_type": "xml" }),
    )
    .await?;
    assert_eq!(response["ok"], false);
    assert_eq!(response["error"]["code"], "INVALID_ARGUMENT");
    Ok(())
}
