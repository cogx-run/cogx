use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use anyhow::Context;
use cogx_core::contract::FrameKind;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::encode_frame;
use cogx_core::contract::parse_frame_layout;
use cogx_tauri::server;
use cogx_tauri::server::ServerConfig;
use cogx_tauri::server::ServerHandle;
use futures_util::SinkExt;
use futures_util::StreamExt;
use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;

const PLUGIN_INDEX: &str =
    "<!DOCTYPE html><html><head><title>Plugin</title></head><body><h1>Plugin</h1></body></html>";

struct TempEnv {
    root: PathBuf,
    workspace: PathBuf,
    plugins: PathBuf,
    host: PathBuf,
    inject: PathBuf,
    logs: PathBuf,
    heartbeat_interval_ms: u64,
    heartbeat_timeout_ms: u64,
}

impl TempEnv {
    fn create(tag: &str) -> anyhow::Result<Self> {
        let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(value) => value.as_nanos(),
            Err(_) => 0,
        };
        let root = std::env::temp_dir().join(format!(
            "cogx-server-test-{tag}-{}-{nanos}",
            std::process::id()
        ));
        let workspace = root.join("workspace");
        let plugins = workspace.join(".cogx").join("plugins");
        let host = root.join("host");
        let logs = root.join("logs");
        let inject = root.join("inject.js");
        fs::create_dir_all(&plugins)?;
        fs::create_dir_all(&host)?;
        fs::write(
            &inject,
            "window.__cogxInjected = true; // fake inject script",
        )?;
        fs::write(
            host.join("control.html"),
            "<!DOCTYPE html><html><head><title>host</title></head><body>host</body></html>",
        )?;
        Ok(Self {
            root,
            workspace,
            plugins,
            host,
            inject,
            logs,
            heartbeat_interval_ms: 0,
            heartbeat_timeout_ms: 0,
        })
    }

    fn with_heartbeat(mut self, interval_ms: u64, timeout_ms: u64) -> Self {
        self.heartbeat_interval_ms = interval_ms;
        self.heartbeat_timeout_ms = timeout_ms;
        self
    }

    fn add_plugin(&self, name: &str, index_html: &str) -> anyhow::Result<PathBuf> {
        let directory = self.plugins.join(name);
        fs::create_dir_all(&directory)?;
        fs::write(directory.join("index.html"), index_html)?;
        Ok(directory)
    }

    async fn start(&self) -> anyhow::Result<ServerHandle> {
        self.start_with_timeout(server::READY_TIMEOUT_SECS).await
    }

    async fn start_with_timeout(&self, timeout_secs: u64) -> anyhow::Result<ServerHandle> {
        let config = ServerConfig {
            workspace_id: WorkspaceId::parse("w-00")?,
            workspace_root: self.workspace.clone(),
            host_root: self.host.clone(),
            inject_script_path: self.inject.clone(),
            log_root: self.logs.clone(),
            ready_timeout_secs: timeout_secs,
            heartbeat_interval_ms: self.heartbeat_interval_ms,
            heartbeat_timeout_ms: self.heartbeat_timeout_ms,
        };
        server::start(config).await
    }
}

impl Drop for TempEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

struct RawResponse {
    status: u16,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl RawResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(|value| value.as_str())
    }

    fn body_text(&self) -> anyhow::Result<String> {
        Ok(String::from_utf8(self.body.clone())?)
    }
}

async fn http_request(
    port: u16,
    method: &str,
    host: Option<&str>,
    path: &str,
    headers: &[(&str, &str)],
) -> anyhow::Result<RawResponse> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
    let mut request = format!("{method} {path} HTTP/1.1\r\n");
    if let Some(value) = host {
        request.push_str(&format!("Host: {value}\r\n"));
    }
    request.push_str("Connection: close\r\n");
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await?;
    let mut buffer: Vec<u8> = Vec::new();
    stream.read_to_end(&mut buffer).await?;
    parse_response(&buffer)
}

fn parse_response(buffer: &[u8]) -> anyhow::Result<RawResponse> {
    let header_end = buffer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .context("response missing header terminator")?;
    let header_text = String::from_utf8(buffer[..header_end].to_vec())?;
    let mut body = buffer[header_end + 4..].to_vec();
    let mut lines = header_text.split("\r\n");
    let status_line = match lines.next() {
        Some(value) => value,
        None => return Err(anyhow::anyhow!("missing status line")),
    };
    let mut status_parts = status_line.split_whitespace();
    let _version = status_parts.next();
    let status_text = match status_parts.next() {
        Some(value) => value,
        None => return Err(anyhow::anyhow!("missing status code")),
    };
    let status = status_text.parse::<u16>()?;
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    if let Some(encoding) = headers.get("transfer-encoding")
        && encoding.contains("chunked")
    {
        body = decode_chunked(&body)?;
    }
    Ok(RawResponse {
        status,
        headers,
        body,
    })
}

fn decode_chunked(data: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut output: Vec<u8> = Vec::new();
    let mut index = 0usize;
    while index < data.len() {
        let relative = match data[index..]
            .windows(2)
            .position(|window| window == b"\r\n")
        {
            Some(value) => value,
            None => break,
        };
        let line_end = index + relative;
        let line = String::from_utf8(data[index..line_end].to_vec())?;
        let size_part = match line.split(';').next() {
            Some(value) => value.trim(),
            None => "",
        };
        let size = usize::try_from(u64::from_str_radix(size_part, 16)?)?;
        index = line_end + 2;
        if size == 0 {
            break;
        }
        let end = index + size;
        if end > data.len() {
            break;
        }
        output.extend_from_slice(&data[index..end]);
        index = end + 2;
    }
    Ok(output)
}

fn extract_bootstrap(html: &str) -> anyhow::Result<Value> {
    let marker = "<script id=\"cogx-bootstrap\" type=\"application/json\">";
    let start = html.find(marker).context("bootstrap script not found")?;
    let rest = &html[start + marker.len()..];
    let end = rest
        .find("</script>")
        .context("bootstrap script not closed")?;
    Ok(serde_json::from_str(&rest[..end])?)
}

type WsStream = tokio_tungstenite::WebSocketStream<TcpStream>;

async fn connect_ws(port: u16, host: &str) -> anyhow::Result<WsStream> {
    let stream = TcpStream::connect(("127.0.0.1", port)).await?;
    let url = format!("ws://{host}/__cogxapi/ws");
    let (ws_stream, _response) = tokio_tungstenite::client_async(url, stream).await?;
    Ok(ws_stream)
}

async fn send_wire(
    ws: &mut WsStream,
    kind: FrameKind,
    header: &Value,
    payload: &[u8],
) -> anyhow::Result<()> {
    let frame = encode_frame(kind, &header.to_string(), payload)?;
    ws.send(Message::Binary(frame.into())).await?;
    Ok(())
}

async fn recv_wire(ws: &mut WsStream) -> anyhow::Result<(FrameKind, Value, Vec<u8>)> {
    loop {
        let next = tokio::time::timeout(Duration::from_secs(3), ws.next())
            .await
            .context("timed out waiting for ws message")?;
        let message = match next {
            Some(value) => value?,
            None => return Err(anyhow::anyhow!("ws stream ended")),
        };
        match message {
            Message::Binary(bytes) => {
                let layout = parse_frame_layout(&bytes)?;
                let header = serde_json::from_slice::<Value>(
                    &bytes[layout.header_start..layout.header_end],
                )?;
                let payload = bytes[layout.payload_start..].to_vec();
                return Ok((layout.kind, header, payload));
            }
            Message::Ping(_) => continue,
            Message::Pong(_) => continue,
            Message::Close(_) => return Err(anyhow::anyhow!("ws closed")),
            Message::Text(_) => return Err(anyhow::anyhow!("unexpected text frame from server")),
            other => return Err(anyhow::anyhow!("unexpected ws message: {other:?}")),
        }
    }
}

async fn recv_json(ws: &mut WsStream) -> anyhow::Result<Value> {
    let (kind, header, _payload) = recv_wire(ws).await?;
    if kind == FrameKind::Response || kind == FrameKind::Push {
        return Ok(header);
    }
    Err(anyhow::anyhow!("unexpected inbound frame kind"))
}

async fn recv_response(ws: &mut WsStream, id: u64) -> anyhow::Result<(Value, Vec<Value>)> {
    let mut pushes: Vec<Value> = Vec::new();
    loop {
        let (kind, frame, _payload) = recv_wire(ws).await?;
        if kind == FrameKind::Push || frame.get("event").is_some() {
            pushes.push(frame);
            continue;
        }
        if frame.get("id").and_then(|value| value.as_u64()) == Some(id) {
            return Ok((frame, pushes));
        }
    }
}

async fn send_request(
    ws: &mut WsStream,
    id: u64,
    token: &str,
    method: &str,
    params: Value,
) -> anyhow::Result<()> {
    let frame = json!({
        "id": id,
        "token": token,
        "method": method,
        "params": params,
    });
    send_wire(ws, FrameKind::Request, &frame, &[]).await
}

async fn send_request_binary(
    ws: &mut WsStream,
    id: u64,
    token: &str,
    method: &str,
    params: Value,
    payload: &[u8],
) -> anyhow::Result<()> {
    let frame = json!({
        "id": id,
        "token": token,
        "method": method,
        "params": params,
    });
    send_wire(ws, FrameKind::Request, &frame, payload).await
}

async fn request(
    ws: &mut WsStream,
    id: u64,
    token: &str,
    method: &str,
    params: Value,
) -> anyhow::Result<Value> {
    send_request(ws, id, token, method, params).await?;
    let (frame, _pushes) = recv_response(ws, id).await?;
    Ok(frame)
}

async fn request_with_payload(
    ws: &mut WsStream,
    id: u64,
    token: &str,
    method: &str,
    params: Value,
) -> anyhow::Result<(Value, Vec<u8>)> {
    send_request(ws, id, token, method, params).await?;
    loop {
        let (kind, frame, payload) = recv_wire(ws).await?;
        if kind == FrameKind::Push || frame.get("event").is_some() {
            continue;
        }
        if frame.get("id").and_then(|value| value.as_u64()) == Some(id) {
            return Ok((frame, payload));
        }
    }
}

fn read_startup_logs(log_root: &std::path::Path) -> anyhow::Result<Vec<Value>> {
    let directory = log_root.join("startup");
    let entries = fs::read_dir(&directory)?;
    let mut records: Vec<Value> = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            records.push(serde_json::from_str::<Value>(line)?);
        }
    }
    Ok(records)
}

fn has_log_record(records: &[Value], plugin_id: &str, phase: &str) -> bool {
    for record in records {
        let same_plugin =
            record.get("plugin_id").and_then(|value| value.as_str()) == Some(plugin_id);
        let same_phase = record.get("phase").and_then(|value| value.as_str()) == Some(phase);
        if same_plugin && same_phase {
            return true;
        }
    }
    false
}

fn count_log_records(records: &[Value], plugin_id: &str, phase: &str) -> usize {
    let mut count = 0usize;
    for record in records {
        let same_plugin =
            record.get("plugin_id").and_then(|value| value.as_str()) == Some(plugin_id);
        let same_phase = record.get("phase").and_then(|value| value.as_str()) == Some(phase);
        if same_plugin && same_phase {
            count += 1;
        }
    }
    count
}

fn read_system_logs(log_root: &std::path::Path) -> anyhow::Result<Vec<Value>> {
    let mut records: Vec<Value> = Vec::new();
    for entry in fs::read_dir(log_root)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
            continue;
        }
        let text = fs::read_to_string(&path)?;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            records.push(serde_json::from_str::<Value>(line)?);
        }
    }
    Ok(records)
}

fn has_error_log(records: &[Value], plugin_id: &str, phase: &str, message_part: &str) -> bool {
    for record in records {
        let same_plugin =
            record.get("plugin_id").and_then(|value| value.as_str()) == Some(plugin_id);
        let same_phase = record.get("phase").and_then(|value| value.as_str()) == Some(phase);
        let same_level = record.get("level").and_then(|value| value.as_str()) == Some("error");
        let message = record
            .get("message")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if same_plugin && same_phase && same_level && message.contains(message_part) {
            return true;
        }
    }
    false
}

#[tokio::test]
async fn host_validation_static_injection_and_headers() -> anyhow::Result<()> {
    let env = TempEnv::create("http")?;
    let plugin_dir = env.add_plugin("pet", PLUGIN_INDEX)?;
    fs::create_dir_all(plugin_dir.join("assets"))?;
    fs::write(
        plugin_dir.join("assets").join("app.js"),
        "console.log('ok');",
    )?;
    fs::write(plugin_dir.join("assets").join("data.bin"), b"0123456789")?;
    let server = env.start().await?;
    let port = server.port;
    let plugin_host = format!("pet.local.w-00.localhost:{port}");
    let host_host = format!("cogx.localhost:{port}");

    // Host 不合法、多一段、缺失一律 400
    let response =
        http_request(port, "GET", Some(&format!("evil.example:{port}")), "/", &[]).await?;
    assert_eq!(response.status, 400);
    let extra = format!("pet.local.w-00.extra.localhost:{port}");
    let response = http_request(port, "GET", Some(&extra), "/", &[]).await?;
    assert_eq!(response.status, 400);
    let response = http_request(port, "GET", None, "/", &[]).await?;
    assert_eq!(response.status, 400);
    // 合法形态但未登记插件
    let unknown = format!("ghost.local.w-00.localhost:{port}");
    let response = http_request(port, "GET", Some(&unknown), "/", &[]).await?;
    assert_eq!(response.status, 404);
    // 未登记实例的插件域也不能拿到注入脚本
    let response = http_request(port, "GET", Some(&unknown), "/__cogxapi/inject.js", &[]).await?;
    assert_eq!(response.status, 404);

    // 插件首页注入引导数据与 inject.js，位置在 </head> 前
    let response = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(response.status, 200);
    let html = response.body_text()?;
    let bootstrap = extract_bootstrap(&html)?;
    assert_eq!(bootstrap["role"], "plugin");
    let token = match bootstrap["token"].as_str() {
        Some(value) => value,
        None => return Err(anyhow::anyhow!("missing token")),
    };
    assert_eq!(token.len(), 32);
    assert_eq!(
        bootstrap["ws_url"],
        format!("ws://cogx.localhost:{port}/__cogxapi/ws")
    );
    assert_eq!(bootstrap["instance"]["workspace_id"], "w-00");
    assert_eq!(bootstrap["instance"]["plugin_id"], "local.pet");
    assert_eq!(bootstrap["instance"]["source"], "local");
    assert_eq!(bootstrap["instance"]["plugin_name"], "pet");
    assert_eq!(bootstrap["instance"]["mode"], "dock");
    let bootstrap_index = html
        .find("cogx-bootstrap")
        .context("bootstrap not in html")?;
    let script_index = html
        .find("/__cogxapi/inject.js")
        .context("inject script not in html")?;
    let head_end = html.find("</head>").context("head end missing")?;
    assert!(bootstrap_index < script_index);
    assert!(script_index < head_end);
    let csp = response
        .header("content-security-policy")
        .context("missing csp")?;
    assert!(csp.contains("default-src 'self'"));
    assert!(csp.contains(&format!("connect-src 'self' ws://cogx.localhost:{port}")));
    assert!(csp.contains(&format!(
        "frame-ancestors 'self' http://cogx.localhost:{port}"
    )));
    assert!(csp.contains("form-action 'none'"));
    assert!(csp.contains("base-uri 'none'"));
    assert_eq!(response.header("cache-control"), Some("no-store"));
    assert_eq!(response.header("referrer-policy"), Some("no-referrer"));
    assert!(response.header("access-control-allow-origin").is_none());

    // 静态资源、Range 与 CSP
    let response = http_request(port, "GET", Some(&plugin_host), "/assets/app.js", &[]).await?;
    assert_eq!(response.status, 200);
    assert_eq!(response.body_text()?, "console.log('ok');");
    assert!(
        response
            .header("content-type")
            .unwrap_or("")
            .contains("javascript")
    );
    assert!(response.header("content-security-policy").is_some());
    assert!(response.header("access-control-allow-origin").is_none());
    let etag = response.header("etag").context("missing etag")?.to_string();
    let response = http_request(
        port,
        "GET",
        Some(&plugin_host),
        "/assets/app.js",
        &[("If-None-Match", &etag)],
    )
    .await?;
    assert_eq!(response.status, 304);
    assert!(response.body.is_empty());

    let response = http_request(
        port,
        "GET",
        Some(&plugin_host),
        "/assets/data.bin",
        &[("Range", "bytes=2-5")],
    )
    .await?;
    assert_eq!(response.status, 206);
    assert_eq!(response.body, b"2345".to_vec());
    assert_eq!(response.header("content-range"), Some("bytes 2-5/10"));

    // 目录、越界、保留路径全部 404
    let response = http_request(port, "GET", Some(&plugin_host), "/assets/", &[]).await?;
    assert_eq!(response.status, 404);
    let response = http_request(port, "GET", Some(&plugin_host), "/assets", &[]).await?;
    assert_eq!(response.status, 404);
    let response = http_request(port, "GET", Some(&plugin_host), "/../inject.js", &[]).await?;
    assert_eq!(response.status, 404);
    let response = http_request(port, "GET", Some(&plugin_host), "/%2e%2e/inject.js", &[]).await?;
    assert_eq!(response.status, 404);
    let response = http_request(
        port,
        "GET",
        Some(&plugin_host),
        "/__cogxapi/secret.txt",
        &[],
    )
    .await?;
    assert_eq!(response.status, 404);

    // 注入脚本本身
    let response =
        http_request(port, "GET", Some(&plugin_host), "/__cogxapi/inject.js", &[]).await?;
    assert_eq!(response.status, 200);
    assert!(
        response
            .header("content-type")
            .unwrap_or("")
            .contains("javascript")
    );
    assert!(response.body_text()?.contains("__cogxInjected"));

    // 宿主页面：只注入宿主令牌引导数据，不注入插件脚本
    let response = http_request(port, "GET", Some(&host_host), "/control.html", &[]).await?;
    assert_eq!(response.status, 200);
    let host_html = response.body_text()?;
    let host_bootstrap = extract_bootstrap(&host_html)?;
    assert_eq!(host_bootstrap["role"], "host");
    let host_token = host_bootstrap["token"].as_str().unwrap_or("");
    assert_eq!(host_token.len(), 32);
    assert_ne!(host_token, token);
    assert_eq!(
        host_bootstrap["ws_url"],
        format!("ws://cogx.localhost:{port}/__cogxapi/ws")
    );
    assert!(!host_html.contains("/__cogxapi/inject.js"));
    let host_csp = response
        .header("content-security-policy")
        .context("missing host csp")?;
    assert!(host_csp.contains("frame-src http://*.localhost:*"));
    assert!(host_csp.contains("frame-ancestors 'none'"));
    assert_eq!(response.header("cache-control"), Some("no-store"));
    assert_eq!(response.header("referrer-policy"), Some("no-referrer"));

    // 宿主域不允许访问插件注入脚本
    let response = http_request(port, "GET", Some(&host_host), "/__cogxapi/inject.js", &[]).await?;
    assert_eq!(response.status, 404);
    Ok(())
}

#[tokio::test]
async fn html_without_head_or_body_still_gets_injected() -> anyhow::Result<()> {
    let env = TempEnv::create("fragment")?;
    env.add_plugin("fragment", "<div>hi</div>")?;
    let server = env.start().await?;
    let host = format!("fragment.local.w-00.localhost:{}", server.port);
    let response = http_request(server.port, "GET", Some(&host), "/", &[]).await?;
    assert_eq!(response.status, 200);
    let html = response.body_text()?;
    let bootstrap_index = html.find("cogx-bootstrap").context("bootstrap missing")?;
    let content_index = html.find("<div>hi</div>").context("content missing")?;
    assert!(bootstrap_index < content_index);
    assert!(html.contains("/__cogxapi/inject.js"));
    Ok(())
}

#[tokio::test]
async fn plugin_directory_with_reserved_entry_is_rejected() -> anyhow::Result<()> {
    let env = TempEnv::create("reserved")?;
    let bad_dir = env.add_plugin("bad", PLUGIN_INDEX)?;
    fs::create_dir_all(bad_dir.join("__cogxapi"))?;
    fs::write(bad_dir.join("__cogxapi").join("secret.txt"), "secret")?;
    let server = env.start().await?;
    let host = format!("bad.local.w-00.localhost:{}", server.port);
    let response = http_request(server.port, "GET", Some(&host), "/", &[]).await?;
    assert_eq!(response.status, 404);
    let response = http_request(
        server.port,
        "GET",
        Some(&host),
        "/__cogxapi/secret.txt",
        &[],
    )
    .await?;
    assert_eq!(response.status, 404);
    Ok(())
}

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
    let beta_page = http_request(port, "GET", Some(&beta_host), "/", &[]).await?;
    let beta_bootstrap = extract_bootstrap(&beta_page.body_text()?)?;
    let beta_token = beta_bootstrap["token"]
        .as_str()
        .context("beta token")?
        .to_string();
    let host_page = http_request(port, "GET", Some(&host_host), "/control.html", &[]).await?;
    let host_bootstrap = extract_bootstrap(&host_page.body_text()?)?;
    let host_token = host_bootstrap["token"]
        .as_str()
        .context("host token")?
        .to_string();

    // token_ready 是纯内存动作，不写启动日志
    assert!(!env.logs.join("startup").exists());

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

    // 内部 ready 握手：实例由 loading 转 ready 并记日志
    let response = request(&mut alpha, 4, &alpha_token, "internal.ready", json!({})).await?;
    assert_eq!(response["ok"], true);
    let response = request(&mut beta, 1, &beta_token, "internal.ready", json!({})).await?;
    assert_eq!(response["ok"], true);
    let records = read_startup_logs(&env.logs)?;
    assert!(has_log_record(&records, "local.alpha", "cogx_api_ready"));
    assert!(has_log_record(&records, "local.beta", "cogx_api_ready"));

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
        json!({ "event": "show" }),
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

    // 插件域不允许升级 /__cogxapi/ws（拒绝即可，不返回 101）
    let response = http_request(
        port,
        "GET",
        Some(&alpha_host),
        "/__cogxapi/ws",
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

#[tokio::test]
async fn ready_timeout_reports_fault_and_keeps_instance() -> anyhow::Result<()> {
    let env = TempEnv::create("timeout")?;
    env.add_plugin("slow", PLUGIN_INDEX)?;
    let mut server = env.start_with_timeout(1).await?;
    let port = server.port;
    let plugin_host = format!("slow.local.w-00.localhost:{port}");
    let page = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(page.status, 200);
    let bootstrap = extract_bootstrap(&page.body_text()?)?;
    let token = bootstrap["token"].as_str().context("token")?.to_string();

    // 等待超过 1 秒超时窗口，只收到故障通知，不自动结束实例
    let fault = tokio::time::timeout(Duration::from_secs(2), server.faults.recv())
        .await?
        .context("fault notice")?;
    assert_eq!(
        fault.kind,
        cogx_core::contract::PluginFaultKind::ReadyTimeout
    );
    assert_eq!(fault.plugin_id.as_str(), "local.slow");
    assert_eq!(fault.domain, "slow.local.w-00.localhost");

    let page = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(page.status, 200);
    let inject = http_request(port, "GET", Some(&plugin_host), "/__cogxapi/inject.js", &[]).await?;
    assert_eq!(inject.status, 200);

    // 令牌仍然有效，用户未选择关闭前实例不结束
    let host_host = format!("cogx.localhost:{port}");
    let mut ws = connect_ws(port, &host_host).await?;
    let response = request(&mut ws, 1, &token, "internal.ready", json!({})).await?;
    assert_eq!(response["ok"], true);

    let records = read_startup_logs(&env.logs)?;
    assert!(has_error_log(
        &records,
        "local.slow",
        "cogx_api_ready",
        "timed out"
    ));
    let system_records = read_system_logs(&env.logs)?;
    let mut has_fault_log = false;
    for record in &system_records {
        if record["event"] == "plugin.fault" && record["result"] == "READY_TIMEOUT" {
            has_fault_log = true;
        }
    }
    assert!(has_fault_log);
    Ok(())
}

#[tokio::test]
async fn heartbeat_timeout_reports_fault_without_closing_plugin() -> anyhow::Result<()> {
    let env = TempEnv::create("heartbeat")?.with_heartbeat(20, 60);
    env.add_plugin("alpha", PLUGIN_INDEX)?;
    let mut server = env.start_with_timeout(5).await?;
    let port = server.port;
    let plugin_host = format!("alpha.local.w-00.localhost:{port}");
    let page = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(page.status, 200);
    let bootstrap = extract_bootstrap(&page.body_text()?)?;
    let token = bootstrap["token"].as_str().context("token")?.to_string();

    let host_host = format!("cogx.localhost:{port}");
    let mut ws = connect_ws(port, &host_host).await?;
    let ready = request(
        &mut ws,
        1,
        &token,
        "internal.ready",
        json!({ "top": true, "visible": true }),
    )
    .await?;
    assert_eq!(ready["ok"], true);

    // 不回应 _cogx_ping，超时后收到故障通知，但实例与页面都不关闭
    let fault = tokio::time::timeout(Duration::from_secs(2), server.faults.recv())
        .await?
        .context("fault notice")?;
    assert_eq!(
        fault.kind,
        cogx_core::contract::PluginFaultKind::HeartbeatTimeout
    );
    assert_eq!(fault.plugin_id.as_str(), "local.alpha");
    let page = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(page.status, 200);

    let system_records = read_system_logs(&env.logs)?;
    let mut has_fault_log = false;
    for record in &system_records {
        if record["event"] == "plugin.fault" && record["result"] == "HEARTBEAT_TIMEOUT" {
            has_fault_log = true;
        }
    }
    assert!(has_fault_log);
    Ok(())
}

#[tokio::test]
async fn storage_roundtrip_binary_list_usage_and_errors() -> anyhow::Result<()> {
    let env = TempEnv::create("storage")?;
    env.add_plugin("alpha", PLUGIN_INDEX)?;
    let server = env.start().await?;
    let port = server.port;
    let plugin_host = format!("alpha.local.w-00.localhost:{port}");
    let page = http_request(port, "GET", Some(&plugin_host), "/", &[]).await?;
    assert_eq!(page.status, 200);
    let bootstrap = extract_bootstrap(&page.body_text()?)?;
    let token = bootstrap["token"].as_str().context("token")?.to_string();
    let host_host = format!("cogx.localhost:{port}");
    let mut ws = connect_ws(port, &host_host).await?;
    let ready = request(&mut ws, 1, &token, "internal.ready", json!({})).await?;
    assert_eq!(ready["ok"], true);

    // 文本写入与读取
    let write = request(
        &mut ws,
        2,
        &token,
        "storage.write",
        json!({ "path": "notes/a", "content": "42" }),
    )
    .await?;
    assert_eq!(write["ok"], true);
    let read = request(
        &mut ws,
        3,
        &token,
        "storage.read",
        json!({ "path": "notes/a" }),
    )
    .await?;
    assert_eq!(read["result"]["content"], "42");

    // 对象由前端 JSON.stringify 后按文本写入
    let profile = "{\"name\":\"Alice\"}";
    let write = request(
        &mut ws,
        4,
        &token,
        "storage.write",
        json!({ "path": "profile", "content": profile }),
    )
    .await?;
    assert_eq!(write["ok"], true);

    // 二进制写入走二进制请求载荷
    let binary_payload: Vec<u8> = vec![0, 1, 2, 255, 128];
    send_request_binary(
        &mut ws,
        5,
        &token,
        "storage.write",
        json!({ "path": "saves/slot1", "content_type": "binary" }),
        &binary_payload,
    )
    .await?;
    let (write_response, _) = recv_response(&mut ws, 5).await?;
    assert_eq!(write_response["ok"], true);

    // 二进制读取返回二进制响应帧与原始载荷
    let (read_response, payload) = request_with_payload(
        &mut ws,
        6,
        &token,
        "storage.read",
        json!({ "path": "saves/slot1", "response_type": "binary" }),
    )
    .await?;
    assert_eq!(read_response["ok"], true);
    assert_eq!(read_response["result"]["byte_length"], 5);
    assert_eq!(payload, binary_payload);

    // 列目录：按名称升序、目录 size/modified 为 null
    let list = request(&mut ws, 7, &token, "storage.list", json!({ "path": "" })).await?;
    let entries = list["result"]["entries"].as_array().context("entries")?;
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0]["path"], "notes");
    assert_eq!(entries[0]["is_directory"], true);
    assert!(entries[0]["size"].is_null());
    assert!(entries[0]["modified"].is_null());
    assert_eq!(entries[1]["path"], "profile");
    assert_eq!(entries[1]["is_directory"], false);
    assert_eq!(entries[1]["size"], profile.len() as u64);
    assert_eq!(entries[2]["path"], "saves");
    assert_eq!(list["result"]["truncated"], false);

    let sub_list = request(
        &mut ws,
        8,
        &token,
        "storage.list",
        json!({ "path": "saves" }),
    )
    .await?;
    assert_eq!(sub_list["result"]["entries"][0]["path"], "saves/slot1");
    assert_eq!(sub_list["result"]["entries"][0]["size"], 5);

    // usage 与写入字节一致
    let expected_used = 2 + profile.len() as u64 + 5;
    let usage = request(&mut ws, 9, &token, "storage.usage", json!({})).await?;
    assert_eq!(usage["result"]["used"], expected_used);
    assert_eq!(usage["result"]["quota"], 1024 * 1024 * 1024u64);

    // 删除目录递归并扣减占用；删不存在幂等
    let deleted = request(
        &mut ws,
        10,
        &token,
        "storage.delete",
        json!({ "path": "saves" }),
    )
    .await?;
    assert_eq!(deleted["ok"], true);
    let deleted_again = request(
        &mut ws,
        11,
        &token,
        "storage.delete",
        json!({ "path": "saves" }),
    )
    .await?;
    assert_eq!(deleted_again["ok"], true);
    let usage = request(&mut ws, 12, &token, "storage.usage", json!({})).await?;
    assert_eq!(usage["result"]["used"], expected_used - 5);

    // 错误码：读不存在 NOT_FOUND，越界路径与删根 INVALID_ARGUMENT
    let missing = request(
        &mut ws,
        13,
        &token,
        "storage.read",
        json!({ "path": "saves/slot1" }),
    )
    .await?;
    assert_eq!(missing["ok"], false);
    assert_eq!(missing["error"]["code"], "NOT_FOUND");

    let escape = request(
        &mut ws,
        14,
        &token,
        "storage.write",
        json!({ "path": "../escape", "content": "x" }),
    )
    .await?;
    assert_eq!(escape["error"]["code"], "INVALID_ARGUMENT");

    let root_delete = request(&mut ws, 15, &token, "storage.delete", json!({ "path": "" })).await?;
    assert_eq!(root_delete["error"]["code"], "INVALID_ARGUMENT");
    Ok(())
}

#[tokio::test]
async fn text_ws_frames_are_rejected_and_logged() -> anyhow::Result<()> {
    let env = TempEnv::create("text-frame")?;
    env.add_plugin("alpha", PLUGIN_INDEX)?;
    let server = env.start().await?;
    let port = server.port;
    let host_host = format!("cogx.localhost:{port}");
    let mut ws = connect_ws(port, &host_host).await?;
    ws.send(Message::Text("{}".into())).await?;
    let next = tokio::time::timeout(Duration::from_secs(2), ws.next()).await?;
    match next {
        None => {}
        Some(Ok(Message::Close(_))) => {}
        Some(Err(_)) => {}
        other => return Err(anyhow::anyhow!("expected close, got {other:?}")),
    }
    let records = read_system_logs(&env.logs)?;
    let mut has_invalid_frame = false;
    for record in &records {
        if record["event"] == "ws.frame" && record["result"] == "INVALID_FRAME" {
            has_invalid_frame = true;
        }
    }
    assert!(has_invalid_frame);
    Ok(())
}
