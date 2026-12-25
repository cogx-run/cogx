// 出网 fetch 集成测试：覆盖双重授权、请求/响应转换、重定向逐跳校验、禁止请求头与超时。

mod common;

use std::fs;

use axum::Router;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header::LOCATION;
use axum::routing::get;
use axum::routing::post;
use common::TempEnv;
use common::connect_ws;
use common::fetch_plugin_token;
use common::http_request_with_body;
use common::read_system_logs;
use common::request;
use common::request_with_binary_payload;
use common::request_with_payload;
use serde_json::json;

const NET_PLUGIN_HTML: &str = r#"<!DOCTYPE html><html><head><title>Net</title>
<script id="cogx-meta" type="application/json">{"title":"Net","permissions":{"network":[{"host":"127.0.0.1","reason":"本机接口"}]}}</script>
</head><body><h1>Net</h1></body></html>"#;

// 启动本机 HTTP 测试服务：提供普通、回显、重定向与慢响应接口。
async fn spawn_mock_outnet() -> anyhow::Result<(u16, tokio::task::JoinHandle<()>)> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let port = listener.local_addr()?.port();
    let app = Router::new()
        .route(
            "/data",
            get(|headers: HeaderMap| async move {
                let echo = headers
                    .get("x-plugin")
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                let mut response_headers = HeaderMap::new();
                response_headers.insert("x-echo", HeaderValue::from_static("yes"));
                (StatusCode::OK, response_headers, format!("hello:{echo}"))
            }),
        )
        .route(
            "/echo",
            post(|body: String| async move { (StatusCode::CREATED, body) }),
        )
        .route(
            "/redirect",
            get(|| async { (StatusCode::FOUND, [(LOCATION, "/data")]) }),
        )
        .route(
            "/redirect-host",
            get(|State(state_port): State<u16>| async move {
                (
                    StatusCode::FOUND,
                    [(LOCATION, format!("http://localhost:{state_port}/data"))],
                )
            }),
        )
        .route(
            "/slow",
            get(|| async {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                (StatusCode::OK, "late")
            }),
        )
        .with_state(port);
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok((port, handle))
}

// 覆盖：未声明/未授权均被拒；批准后文本、二进制、重定向与超时行为正确，审计日志带主机名。
#[tokio::test]
async fn fetch_requires_declaration_and_grant_and_proxies_requests() -> anyhow::Result<()> {
    let (mock_port, mock_handle) = spawn_mock_outnet().await?;
    let env = TempEnv::create("fetch-api")?;
    env.add_plugin("net", NET_PLUGIN_HTML)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let plugin_token = fetch_plugin_token(port, "net").await?;
    let mut host = connect_ws(port, &host_host).await?;
    let mut plugin = connect_ws(port, &host_host).await?;
    let target = format!("http://127.0.0.1:{mock_port}/data");

    // 1. 未授权拒绝并带授权面板地址
    let denied = request(
        &mut plugin,
        1,
        &plugin_token,
        "fetch",
        json!({ "url": target }),
    )
    .await?;
    assert_eq!(denied["ok"], false);
    assert_eq!(denied["error"]["code"], "PERMISSION_DENIED");
    assert!(denied["error"].get("action_url").is_none());

    // 2. 授权记录声明摘要可读取
    let fetched = request(
        &mut host,
        1,
        &host_token,
        "permission.detail",
        json!({ "workspace_id": "w-00", "plugin_id": "local.net" }),
    )
    .await?;
    assert_eq!(fetched["ok"], true);
    assert_eq!(fetched["result"]["record"]["network"], json!([]));
    let detail = request(
        &mut host,
        10,
        &host_token,
        "plugin.detail",
        json!({ "workspace_id": "w-00", "plugin_id": "local.net" }),
    )
    .await?;
    assert_eq!(detail["ok"], true);
    assert_eq!(
        detail["result"]["plugin"]["meta"]["permissions"]["network"][0]["host"],
        "127.0.0.1"
    );

    // 3. 只授权了未声明的主机 localhost：仍拒绝（双重授权）
    let localhost_granted = request(
        &mut host,
        2,
        &host_token,
        "permission.set",
        json!({ "workspace_id": "w-00", "plugin_id": "local.net", "network": { "host": "localhost", "allowed": true } }),
    )
    .await?;
    assert_eq!(localhost_granted["ok"], true);
    let undeclared = request(
        &mut plugin,
        2,
        &plugin_token,
        "fetch",
        json!({ "url": format!("http://localhost:{mock_port}/data") }),
    )
    .await?;
    assert_eq!(undeclared["error"]["code"], "PERMISSION_DENIED");

    // 4. 批准声明过的 127.0.0.1 后可出网：GET 带自定义头
    let granted = request(
        &mut host,
        3,
        &host_token,
        "permission.set",
        json!({ "workspace_id": "w-00", "plugin_id": "local.net", "network": { "host": "127.0.0.1", "allowed": true } }),
    )
    .await?;
    assert_eq!(granted["ok"], true);
    let (response, payload) = request_with_payload(
        &mut plugin,
        3,
        &plugin_token,
        "fetch",
        json!({
            "url": target,
            "method": "GET",
            "headers": { "X-Plugin": "hi" },
            "timeout": 5000
        }),
    )
    .await?;
    assert_eq!(response["ok"], true);
    assert_eq!(response["result"]["status"], 200);
    assert_eq!(response["result"]["headers"]["x-echo"], "yes");
    assert_eq!(payload, b"hello:hi");

    // 5. POST 文本请求体回显
    let (echo_response, echo_payload) = request_with_payload(
        &mut plugin,
        4,
        &plugin_token,
        "fetch",
        json!({
            "url": format!("http://127.0.0.1:{mock_port}/echo"),
            "method": "POST",
            "body": "text-body"
        }),
    )
    .await?;
    assert_eq!(echo_response["result"]["status"], 201);
    assert_eq!(echo_payload, b"text-body");

    // 6. POST 二进制请求体走原始载荷
    let (binary_response, binary_payload) = request_with_binary_payload(
        &mut plugin,
        5,
        &plugin_token,
        "fetch",
        json!({
            "url": format!("http://127.0.0.1:{mock_port}/echo"),
            "method": "POST",
            "body_type": "binary"
        }),
        &[1, 2, 3],
    )
    .await?;
    assert_eq!(binary_response["ok"], true);
    assert_eq!(binary_response["result"]["status"], 201);
    assert_eq!(binary_payload, vec![1, 2, 3]);

    // 7. 同主机重定向自动跟随；跳出白名单的重定向抛 PERMISSION_DENIED
    let (redirect_response, redirect_payload) = request_with_payload(
        &mut plugin,
        6,
        &plugin_token,
        "fetch",
        json!({ "url": format!("http://127.0.0.1:{mock_port}/redirect") }),
    )
    .await?;
    assert_eq!(
        redirect_response["result"]["status"], 200,
        "redirect response: {redirect_response}"
    );
    assert_eq!(redirect_payload, b"hello:");

    let bad_redirect = request(
        &mut plugin,
        7,
        &plugin_token,
        "fetch",
        json!({ "url": format!("http://127.0.0.1:{mock_port}/redirect-host") }),
    )
    .await?;
    assert_eq!(bad_redirect["ok"], false);
    assert_eq!(bad_redirect["error"]["code"], "PERMISSION_DENIED");

    // 8. 禁止请求头、非法协议与超时
    let forbidden_header = request(
        &mut plugin,
        8,
        &plugin_token,
        "fetch",
        json!({
            "url": target,
            "headers": { "Cookie": "session=1" }
        }),
    )
    .await?;
    assert_eq!(forbidden_header["error"]["code"], "INVALID_ARGUMENT");
    let bad_scheme = request(
        &mut plugin,
        9,
        &plugin_token,
        "fetch",
        json!({ "url": "ftp://127.0.0.1/data" }),
    )
    .await?;
    assert_eq!(bad_scheme["error"]["code"], "INVALID_ARGUMENT");
    let timed_out = request(
        &mut plugin,
        10,
        &plugin_token,
        "fetch",
        json!({
            "url": format!("http://127.0.0.1:{mock_port}/slow"),
            "timeout": 30
        }),
    )
    .await?;
    assert_eq!(timed_out["error"]["code"], "TIMEOUT");

    // 9. 审计日志记录主机名与授权结果
    let logs = read_system_logs(&env.logs)?;
    let mut found_ok = false;
    let mut found_denied = false;
    for log in &logs {
        if log["event"] != "fetch" || log["plugin_id"] != "local.net" {
            continue;
        }
        let message = log["message"].as_str().unwrap_or("");
        if log["result"] == "OK"
            && message.contains("target=127.0.0.1")
            && message.contains("auth=allowed")
        {
            found_ok = true;
        }
        if log["result"] == "PERMISSION_DENIED"
            && message.contains("target=127.0.0.1")
            && message.contains("auth=denied")
        {
            found_denied = true;
        }
    }
    assert!(found_ok, "successful fetch audit log missing");
    assert!(found_denied, "denied fetch audit log missing");

    mock_handle.abort();
    Ok(())
}

// 覆盖：带端口的网络权限只放行同一端口，不带端口的授权也不能匹配带端口的声明。
#[tokio::test]
async fn fetch_respects_port_in_network_permission() -> anyhow::Result<()> {
    let (mock_port, mock_handle) = spawn_mock_outnet().await?;
    let other_port = if mock_port == u16::MAX {
        1
    } else {
        mock_port + 1
    };
    let html = format!(
        r#"<!DOCTYPE html><html><head><title>NetPort</title>
<script id="cogx-meta" type="application/json">{{"title":"NetPort","permissions":{{"network":[{{"host":"127.0.0.1:{mock_port}","reason":"本机接口"}}]}}}}</script>
</head><body><h1>NetPort</h1></body></html>"#
    );
    let env = TempEnv::create("fetch-port")?;
    env.add_plugin("netport", &html)?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let host_token = env.host_token(port).await?;
    let plugin_token = fetch_plugin_token(port, "netport").await?;
    let mut host = connect_ws(port, &host_host).await?;
    let mut plugin = connect_ws(port, &host_host).await?;
    let target = format!("http://127.0.0.1:{mock_port}/data");

    let denied = request(
        &mut plugin,
        1,
        &plugin_token,
        "fetch",
        json!({ "url": target }),
    )
    .await?;
    assert_eq!(denied["error"]["code"], "PERMISSION_DENIED");

    // 只授权裸主机不能命中带端口的声明
    let bare_granted = request(
        &mut host,
        1,
        &host_token,
        "permission.set",
        json!({ "workspace_id": "w-00", "plugin_id": "local.netport", "network": { "host": "127.0.0.1", "allowed": true } }),
    )
    .await?;
    assert_eq!(bare_granted["ok"], true);
    let still_denied = request(
        &mut plugin,
        2,
        &plugin_token,
        "fetch",
        json!({ "url": format!("http://127.0.0.1:{mock_port}/data") }),
    )
    .await?;
    assert_eq!(still_denied["error"]["code"], "PERMISSION_DENIED");

    // 按声明的主机与端口授权后可访问同一端口
    let exact_granted = request(
        &mut host,
        2,
        &host_token,
        "permission.set",
        json!({ "workspace_id": "w-00", "plugin_id": "local.netport", "network": { "host": format!("127.0.0.1:{mock_port}"), "allowed": true } }),
    )
    .await?;
    assert_eq!(exact_granted["ok"], true);
    let (response, payload) = request_with_payload(
        &mut plugin,
        3,
        &plugin_token,
        "fetch",
        json!({ "url": target }),
    )
    .await?;
    assert_eq!(response["ok"], true);
    assert_eq!(response["result"]["status"], 200);
    assert_eq!(payload, b"hello:");

    // 换一个端口仍被拒绝
    let other_denied = request(
        &mut plugin,
        4,
        &plugin_token,
        "fetch",
        json!({ "url": format!("http://127.0.0.1:{other_port}/data") }),
    )
    .await?;
    assert_eq!(other_denied["error"]["code"], "PERMISSION_DENIED");

    mock_handle.abort();
    Ok(())
}

// 覆盖：本地读取带 X-Cogx-Raw 跳过 HTML 注入并返回原始字节；点路径一律 404。
#[tokio::test]
async fn raw_fetch_skips_injection_and_hidden_paths_are_blocked() -> anyhow::Result<()> {
    let env = TempEnv::create("fetch-raw")?;
    env.add_plugin("net", NET_PLUGIN_HTML)?;
    // 放一个隐藏文件验证点路径被拒绝
    fs::write(env.plugins.join("net").join(".secret"), "hidden")?;
    let server = env.start_with_timeout(5).await?;
    let port = server.port;
    let plugin_host = format!("net.local.w-00.localhost:{port}");

    let injected = http_request_with_body(port, "GET", Some(&plugin_host), "/", &[], &[]).await?;
    assert_eq!(injected.status, 200);
    assert_eq!(injected.header("cache-control"), Some("no-store"));
    assert_eq!(injected.header("etag"), None);
    let injected_html = injected.body_text()?;
    assert!(injected_html.contains("cogx-bootstrap"));

    let raw = http_request_with_body(
        port,
        "GET",
        Some(&plugin_host),
        "/",
        &[("X-Cogx-Raw", "1")],
        &[],
    )
    .await?;
    assert_eq!(raw.status, 200);
    assert_eq!(raw.header("cache-control"), Some("no-store"));
    assert_eq!(raw.header("etag"), None);
    let raw_html = raw.body_text()?;
    assert!(!raw_html.contains("cogx-bootstrap"));
    assert!(raw_html.contains("<title>Net</title>"));

    let hidden = http_request_with_body(
        port,
        "GET",
        Some(&plugin_host),
        "/.secret",
        &[("X-Cogx-Raw", "1")],
        &[],
    )
    .await?;
    assert_eq!(hidden.status, 404);
    Ok(())
}
