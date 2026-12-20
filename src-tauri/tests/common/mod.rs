// 集成测试共享辅助：临时环境、HTTP/WS 请求与日志读取。
#![allow(dead_code)]

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

use anyhow::Context;
use cogx_core::contract::FrameKind;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::WorkspaceRecord;
use cogx_core::contract::encode_frame;
use cogx_core::contract::parse_frame_layout;
use cogx_core::file::write_atomic;
use cogx_tauri::server;
use cogx_tauri::server::ServerConfig;
use cogx_tauri::server::ServerHandle;
use cogx_tauri::window::WindowRequest;
use futures_util::SinkExt;
use futures_util::StreamExt;
use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::unbounded_channel;
use tokio_tungstenite::tungstenite::Message;

pub const PLUGIN_INDEX: &str =
    "<!DOCTYPE html><html><head><title>Plugin</title></head><body><h1>Plugin</h1></body></html>";

pub struct TempEnv {
    pub root: PathBuf,
    pub workspace: PathBuf,
    pub plugins: PathBuf,
    pub built_in: PathBuf,
    pub host: PathBuf,
    pub inject: PathBuf,
    pub ipc_inject: PathBuf,
    pub logs: PathBuf,
    pub registry: PathBuf,
    pub state_sync_interval_ms: u64,
    pub state_sync_timeout_ms: u64,
}

impl TempEnv {
    pub fn create(tag: &str) -> anyhow::Result<Self> {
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
        let built_in = root.join("built-in");
        let host = root.join("host");
        let logs = root.join("logs");
        let inject = root.join("inject.js");
        let ipc_inject = root.join("inject-ipc.js");
        let registry = root.join("global").join("workspaces.json");
        fs::create_dir_all(&plugins)?;
        fs::create_dir_all(&built_in)?;
        fs::create_dir_all(&host)?;
        fs::write(
            &inject,
            "window.__cogxInjected = true; // fake inject script",
        )?;
        fs::write(
            &ipc_inject,
            "window.__cogxIpcInjected = true; // fake ipc inject script",
        )?;
        fs::write(
            host.join("control.html"),
            "<!DOCTYPE html><html><head><title>host</title></head><body>host</body></html>",
        )?;
        fs::write(
            host.join("workspace.html"),
            "<!DOCTYPE html><html><head><title>workspace</title></head><body>workspace</body></html>",
        )?;
        fs::write(
            host.join("presets.html"),
            "<!DOCTYPE html><html><head><title>presets</title></head><body>presets</body></html>",
        )?;
        fs::write(
            host.join("dock.html"),
            "<!DOCTYPE html><html><head><title>dock</title></head><body>dock</body></html>",
        )?;
        fs::write(
            host.join("dialog.html"),
            "<!DOCTYPE html><html><head><title>dialog</title></head><body>dialog</body></html>",
        )?;
        let canonical_workspace = fs::canonicalize(&workspace)?;
        let records = vec![WorkspaceRecord {
            workspace_id: WorkspaceId::parse("w-00")?,
            name: "test".to_string(),
            path: canonical_workspace.to_string_lossy().to_string(),
            last_opened_at: None,
            open_on_startup: true,
        }];
        write_atomic(&registry, &serde_json::to_vec_pretty(&records)?)?;
        Ok(Self {
            root,
            workspace,
            plugins,
            built_in,
            host,
            inject,
            ipc_inject,
            logs,
            registry,
            state_sync_interval_ms: 0,
            state_sync_timeout_ms: 0,
        })
    }

    pub fn with_state_sync(mut self, interval_ms: u64, timeout_ms: u64) -> Self {
        self.state_sync_interval_ms = interval_ms;
        self.state_sync_timeout_ms = timeout_ms;
        self
    }

    /// 把工作区登记项改为不随启动打开，用于验证按需 workspace.open。
    pub fn set_open_on_startup(&self, open_on_startup: bool) -> anyhow::Result<()> {
        self.set_startup_record(open_on_startup, None)
    }

    /// 写入单条工作区登记记录，可指定最后打开时间，用于验证启动偏好。
    pub fn set_startup_record(
        &self,
        open_on_startup: bool,
        last_opened_at: Option<i64>,
    ) -> anyhow::Result<()> {
        let canonical_workspace = fs::canonicalize(&self.workspace)?;
        let records = vec![WorkspaceRecord {
            workspace_id: WorkspaceId::parse("w-00")?,
            name: "test".to_string(),
            path: canonical_workspace.to_string_lossy().to_string(),
            last_opened_at,
            open_on_startup,
        }];
        write_atomic(&self.registry, &serde_json::to_vec_pretty(&records)?)?;
        Ok(())
    }

    /// 全局设置文件路径：`<temp>/global/settings.json`。
    pub fn settings_path(&self) -> PathBuf {
        self.root.join("global").join("settings.json")
    }

    /// 写入全局设置文件，用于验证启动模式与批量拉起偏好。
    pub fn write_settings(&self, settings: &Value) -> anyhow::Result<()> {
        write_atomic(&self.settings_path(), &serde_json::to_vec_pretty(settings)?)?;
        Ok(())
    }

    pub fn add_plugin(&self, name: &str, index_html: &str) -> anyhow::Result<PathBuf> {
        let directory = self.plugins.join(name);
        fs::create_dir_all(&directory)?;
        fs::write(directory.join("index.html"), index_html)?;
        self.append_plugin_entry(name, true, true)?;
        Ok(directory)
    }

    /// 只写插件源码目录与 index.html，不写入 plugins.json 收藏项。
    pub fn write_plugin_source(&self, name: &str, index_html: &str) -> anyhow::Result<PathBuf> {
        let directory = self.plugins.join(name);
        fs::create_dir_all(&directory)?;
        fs::write(directory.join("index.html"), index_html)?;
        Ok(directory)
    }

    /// 写入内置插件源码目录与 index.html，不写入工作区 plugins.json。
    pub fn add_built_in_plugin(&self, name: &str, index_html: &str) -> anyhow::Result<PathBuf> {
        let directory = self.built_in.join(name);
        fs::create_dir_all(&directory)?;
        fs::write(directory.join("index.html"), index_html)?;
        Ok(directory)
    }

    // 向 .cogx/plugins.json 追加或更新测试插件条目。
    fn append_plugin_entry(
        &self,
        name: &str,
        enabled: bool,
        open_with_workspace: bool,
    ) -> anyhow::Result<()> {
        let path = self.workspace.join(".cogx").join("plugins.json");
        let mut entries: Vec<Value> = match fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => Vec::new(),
        };
        let mut replaced = false;
        for entry in &mut entries {
            if entry.get("plugin_name").and_then(Value::as_str) == Some(name) {
                entry["enabled"] = json!(enabled);
                entry["open_with_workspace"] = json!(open_with_workspace);
                replaced = true;
            }
        }
        if !replaced {
            entries.push(json!({
                "source": "local",
                "plugin_name": name,
                "enabled": enabled,
                "open_with_workspace": open_with_workspace,
            }));
        }
        let mut bytes = serde_json::to_vec_pretty(&entries)?;
        bytes.push(b'\n');
        write_atomic(&path, &bytes)?;
        Ok(())
    }

    /// 导入上传缓存根目录：测试环境落在临时全局目录下。
    pub fn import_root(&self) -> PathBuf {
        self.root.join("global").join("cache").join("import")
    }

    /// 全局缓存根目录。
    pub fn cache_root(&self) -> PathBuf {
        self.root.join("global").join("cache")
    }

    pub fn build_config(&self, timeout_secs: u64) -> ServerConfig {
        ServerConfig {
            host_root: self.host.clone(),
            built_in_root: self.built_in.clone(),
            inject_script_path: self.inject.clone(),
            ipc_inject_script_path: self.ipc_inject.clone(),
            log_root: self.logs.clone(),
            workspace_registry_path: self.registry.clone(),
            import_cache_root: self.import_root(),
            cache_root: self.root.join("global").join("cache"),
            settings_path: self.root.join("global").join("settings.json"),
            sources_root: self.root.join("global").join("sources"),
            ready_timeout_secs: timeout_secs,
            state_sync_interval_ms: self.state_sync_interval_ms,
            state_sync_timeout_ms: self.state_sync_timeout_ms,
            window_requests: None,
            app_handle: None,
        }
    }

    pub async fn start(&self) -> anyhow::Result<ServerHandle> {
        self.start_with_timeout(server::READY_TIMEOUT_SECS).await
    }

    pub async fn start_with_timeout(&self, timeout_secs: u64) -> anyhow::Result<ServerHandle> {
        let config = self.build_config(timeout_secs);
        server::start(config).await
    }

    /// 带窗口请求通道启动，返回服务句柄与窗口请求接收端。
    pub async fn start_with_windows(
        &self,
        timeout_secs: u64,
    ) -> anyhow::Result<(ServerHandle, UnboundedReceiver<WindowRequest>)> {
        let (sender, receiver) = unbounded_channel();
        let mut config = self.build_config(timeout_secs);
        config.window_requests = Some(sender);
        let handle = server::start(config).await?;
        Ok((handle, receiver))
    }

    /// 读取宿主页引导数据里的宿主令牌。
    pub async fn host_token(&self, port: u16) -> anyhow::Result<String> {
        let host = format!("cogx.localhost:{port}");
        let page = http_request(port, "GET", Some(&host), "/control.html", &[]).await?;
        let bootstrap = extract_bootstrap(&page.body_text()?)?;
        bootstrap["token"]
            .as_str()
            .map(|value| value.to_string())
            .context("host token missing")
    }
}

impl Drop for TempEnv {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub struct RawResponse {
    pub status: u16,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl RawResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(|value| value.as_str())
    }

    pub fn body_text(&self) -> anyhow::Result<String> {
        Ok(String::from_utf8(self.body.clone())?)
    }
}

pub async fn http_request(
    port: u16,
    method: &str,
    host: Option<&str>,
    path: &str,
    headers: &[(&str, &str)],
) -> anyhow::Result<RawResponse> {
    http_request_with_body(port, method, host, path, headers, &[]).await
}

/// 带请求体的 HTTP 请求辅助：按 Content-Length 发送字节后读取完整响应。
pub async fn http_request_with_body(
    port: u16,
    method: &str,
    host: Option<&str>,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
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
    request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).await?;
    stream.write_all(body).await?;
    let mut buffer: Vec<u8> = Vec::new();
    loop {
        let mut chunk = [0u8; 4096];
        match stream.read(&mut chunk).await {
            Ok(0) => break,
            Ok(read) => buffer.extend_from_slice(&chunk[..read]),
            // 服务端提前拒绝未读完的请求体时可能发送 RST，按连接结束处理已收到的响应。
            Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => break,
            Err(error) => return Err(error.into()),
        }
    }
    parse_response(&buffer)
}

/// 用内存 zip writer 打包测试插件包，返回完整 zip 字节。
pub fn build_zip_bytes(entries: &[(&str, &[u8])]) -> anyhow::Result<Vec<u8>> {
    let cursor = std::io::Cursor::new(Vec::new());
    let mut writer = zip::ZipWriter::new(cursor);
    let options: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default();
    for (name, content) in entries {
        if name.ends_with('/') {
            writer.add_directory(*name, options)?;
            continue;
        }
        writer.start_file(*name, options)?;
        writer.write_all(content)?;
    }
    let cursor = writer.finish()?;
    Ok(cursor.into_inner())
}

pub fn parse_response(buffer: &[u8]) -> anyhow::Result<RawResponse> {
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

pub fn decode_chunked(data: &[u8]) -> anyhow::Result<Vec<u8>> {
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

pub fn extract_bootstrap(html: &str) -> anyhow::Result<Value> {
    let marker = "<script id=\"cogx-bootstrap\" type=\"application/json\">";
    let start = html.find(marker).context("bootstrap script not found")?;
    let rest = &html[start + marker.len()..];
    let end = rest
        .find("</script>")
        .context("bootstrap script not closed")?;
    Ok(serde_json::from_str(&rest[..end])?)
}

pub type WsStream = tokio_tungstenite::WebSocketStream<TcpStream>;

// 拼出测试工作区 w-00 下指定插件的 Host。
pub fn plugin_host(port: u16, plugin: &str) -> String {
    format!("{plugin}.local.w-00.localhost:{port}")
}

/// 访问插件首页并取出引导数据里的令牌。
pub async fn fetch_plugin_token(port: u16, plugin: &str) -> anyhow::Result<String> {
    let host = plugin_host(port, plugin);
    let page = http_request(port, "GET", Some(&host), "/", &[]).await?;
    if page.status != 200 {
        return Err(anyhow::anyhow!("plugin page status {}", page.status));
    }
    let bootstrap = extract_bootstrap(&page.body_text()?)?;
    bootstrap["token"]
        .as_str()
        .map(|value| value.to_string())
        .context("plugin token missing")
}

pub async fn connect_ws(port: u16, host: &str) -> anyhow::Result<WsStream> {
    let stream = TcpStream::connect(("127.0.0.1", port)).await?;
    let url = format!("ws://{host}/__cogxapi/ws");
    let (ws_stream, _response) = tokio_tungstenite::client_async(url, stream).await?;
    Ok(ws_stream)
}

pub async fn send_wire(
    ws: &mut WsStream,
    kind: FrameKind,
    header: &Value,
    payload: &[u8],
) -> anyhow::Result<()> {
    let frame = encode_frame(kind, &header.to_string(), payload)?;
    ws.send(Message::Binary(frame.into())).await?;
    Ok(())
}

pub async fn recv_wire(ws: &mut WsStream) -> anyhow::Result<(FrameKind, Value, Vec<u8>)> {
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

pub async fn recv_json(ws: &mut WsStream) -> anyhow::Result<Value> {
    let (kind, header, _payload) = recv_wire(ws).await?;
    if kind == FrameKind::Response || kind == FrameKind::Push {
        return Ok(header);
    }
    Err(anyhow::anyhow!("unexpected inbound frame kind"))
}

pub async fn recv_response(ws: &mut WsStream, id: u64) -> anyhow::Result<(Value, Vec<Value>)> {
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

pub async fn send_request(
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

pub async fn send_request_binary(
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

pub async fn request(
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

/// 发起带二进制请求载荷的请求，并等待指定 id 的响应帧及其二进制响应载荷。
pub async fn request_with_binary_payload(
    ws: &mut WsStream,
    id: u64,
    token: &str,
    method: &str,
    params: Value,
    request_payload: &[u8],
) -> anyhow::Result<(Value, Vec<u8>)> {
    send_request_binary(ws, id, token, method, params, request_payload).await?;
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

pub async fn request_with_payload(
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

pub fn read_startup_logs(log_root: &std::path::Path) -> anyhow::Result<Vec<Value>> {
    cogx_core::logs::flush_root(log_root);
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

pub fn has_log_record(records: &[Value], plugin_id: &str, phase: &str) -> bool {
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

pub fn count_log_records(records: &[Value], plugin_id: &str, phase: &str) -> usize {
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

pub fn read_system_logs(log_root: &std::path::Path) -> anyhow::Result<Vec<Value>> {
    cogx_core::logs::flush_root(log_root);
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

pub fn has_error_log(records: &[Value], plugin_id: &str, phase: &str, message_part: &str) -> bool {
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
