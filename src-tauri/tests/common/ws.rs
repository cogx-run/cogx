use std::time::Duration;

use anyhow::Context;
use cogx_core::contract::FrameKind;
use cogx_core::contract::encode_frame;
use cogx_core::contract::parse_frame_layout;
use futures_util::SinkExt;
use futures_util::StreamExt;
use serde_json::Value;
use serde_json::json;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;

use super::http::extract_bootstrap;
use super::http::http_request;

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
    let url = format!("ws://{host}/__plugin_api/ws");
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
        let next = tokio::time::timeout(Duration::from_secs(10), ws.next())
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
