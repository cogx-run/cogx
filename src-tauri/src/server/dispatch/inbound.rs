use std::sync::Arc;

use cogx_core::contract::ErrorCode;
use cogx_core::contract::FrameKind;
use cogx_core::contract::HostError;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::RequestFrame;
use cogx_core::contract::ResponseFrame;
use cogx_core::contract::encode_frame;
use cogx_core::contract::parse_frame_layout;
use cogx_core::identity::Token;
use serde_json::Value;
use tokio::sync::mpsc::Sender;

use super::audit::log_level_for_error;
use super::handle_request;
use crate::state::ServerState;

/// 处理一条二进制 WS 消息：解析帧并交给与传输无关的请求入口，结果写回连接发送通道。
pub(crate) async fn process_binary_message(
    state: &Arc<ServerState>,
    connection_id: PageConnectionId,
    tx: &Sender<Vec<u8>>,
    bytes: Vec<u8>,
) {
    if let Some(response) = process_binary_request(state, connection_id, bytes, "ws", None).await
        && tx.send(response).await.is_err()
    {
        state.logger().log_system(
            "warn",
            None,
            None,
            "ws.send",
            "DISCONNECTED",
            Some("connection closed before response was sent"),
        );
    }
}

/// 解析一条二进制帧并返回编码后的响应帧；帧非法或非请求类型返回 None。
///
/// `transport` 只用于日志事件前缀（`ws` / `ipc`）；`token_override` 供 Weblet IPC
/// 按 WebView 标签由宿主补全令牌，不依赖页面传入。
pub(crate) async fn process_binary_request(
    state: &Arc<ServerState>,
    connection_id: PageConnectionId,
    bytes: Vec<u8>,
    transport: &str,
    token_override: Option<Token>,
) -> Option<Vec<u8>> {
    let frame_event = format!("{transport}.frame");
    let layout = match parse_frame_layout(&bytes) {
        Ok(value) => value,
        Err(error) => {
            let message = error.to_string();
            state.logger().log_system(
                "warn",
                None,
                None,
                frame_event.as_str(),
                "INVALID_FRAME",
                Some(message.as_str()),
            );
            return None;
        }
    };
    if layout.kind != FrameKind::Request {
        state.logger().log_system(
            "warn",
            None,
            None,
            frame_event.as_str(),
            "INVALID_FRAME",
            Some("inbound frame kind must be request"),
        );
        return None;
    }
    let header = &bytes[layout.header_start..layout.header_end];
    let frame: RequestFrame = match serde_json::from_slice(header) {
        Ok(value) => value,
        Err(error) => {
            let message = error.to_string();
            let request_event = format!("{transport}.request");
            state.logger().log_system(
                log_level_for_error(ErrorCode::InvalidArgument),
                None,
                None,
                request_event.as_str(),
                "INVALID_ARGUMENT",
                Some(message.as_str()),
            );
            let id = serde_json::from_slice::<Value>(header)
                .ok()
                .and_then(|value| value.get("id").and_then(Value::as_u64));
            if let Some(id) = id {
                return encode_response_frame(
                    ResponseFrame::error(id, HostError::new(ErrorCode::InvalidArgument, message)),
                    &[],
                );
            }
            return None;
        }
    };
    let mut frame = frame;
    if let Some(token) = token_override {
        frame.token = token.as_str().to_string();
    }
    let payload = &bytes[layout.payload_start..];
    let response = handle_request(state, connection_id, frame, payload, transport).await;
    let id = response.frame.id();
    if let Some(bytes) = encode_response_frame(response.frame, &response.payload) {
        return Some(bytes);
    }
    // 编码失败时记录日志并回一个最小错误帧，避免客户端只能等到超时。
    let event = format!("{transport}.response");
    state.logger().log_system(
        "error",
        None,
        None,
        event.as_str(),
        "INTERNAL",
        Some("failed to encode response frame"),
    );
    encode_response_frame(
        ResponseFrame::error(
            id,
            HostError::new(ErrorCode::Internal, "response encoding failed"),
        ),
        &[],
    )
}

// 把响应头与原始载荷编码成二进制帧；序列化或编码失败返回 None。
fn encode_response_frame(frame: ResponseFrame, payload: &[u8]) -> Option<Vec<u8>> {
    let header = serde_json::to_string(&frame).ok()?;
    encode_frame(FrameKind::Response, &header, payload).ok()
}
