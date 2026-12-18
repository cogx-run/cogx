// 插件 API 分发层：帧解析、身份识别、方法分流与统一响应编码。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::FrameKind;
use cogx_core::contract::HostError;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginError;
use cogx_core::contract::RequestFrame;
use cogx_core::contract::ResponseFrame;
use cogx_core::contract::encode_frame;
use cogx_core::contract::parse_frame_layout;
use cogx_core::identity::TokenIdentity;
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use self::events::handle_events_emit;
use self::events::handle_events_off;
use self::events::handle_events_on;
use self::internal::handle_page_ready;
use self::internal::handle_page_state;
use self::internal::handle_pong;
use self::internal::handle_ready;
use self::storage::handle_storage_delete;
use self::storage::handle_storage_list;
use self::storage::handle_storage_read;
use self::storage::handle_storage_usage;
use self::storage::handle_storage_write;
use super::auth::is_host_identity;
use crate::host;
use crate::state::ServerState;

mod events;
mod internal;
mod storage;

/// 分发处理器的统一返回值：JSON 结果加可选的原始二进制载荷。
struct DispatchOutput {
    /// 写入响应帧头 `result` 字段的 JSON。
    result: Value,
    /// 写入响应帧载荷的原始字节；纯文本方法为空。
    payload: Option<Vec<u8>>,
}

impl DispatchOutput {
    /// 构造不带原始载荷的 JSON 输出。
    fn json(result: Value) -> Self {
        Self {
            result,
            payload: None,
        }
    }
}

/// 处理一条二进制 WS 消息：解析帧前缀与 JSON 头，原始载荷原样交给业务层。
pub(crate) fn process_binary_message(
    state: &Arc<ServerState>,
    connection_id: PageConnectionId,
    tx: &UnboundedSender<Vec<u8>>,
    bytes: Vec<u8>,
) {
    let layout = match parse_frame_layout(&bytes) {
        Ok(value) => value,
        Err(error) => {
            let message = error.to_string();
            state.logger.log_system(
                "warn",
                None,
                None,
                "ws.frame",
                "INVALID_FRAME",
                Some(message.as_str()),
            );
            return;
        }
    };
    if layout.kind != FrameKind::Request {
        state.logger.log_system(
            "warn",
            None,
            None,
            "ws.frame",
            "INVALID_FRAME",
            Some("inbound frame kind must be request"),
        );
        return;
    }
    let header = &bytes[layout.header_start..layout.header_end];
    let frame: RequestFrame = match serde_json::from_slice(header) {
        Ok(value) => value,
        Err(error) => {
            let message = error.to_string();
            state.logger.log_system(
                "error",
                None,
                None,
                "ws.request",
                "INVALID_ARGUMENT",
                Some(message.as_str()),
            );
            let id = serde_json::from_slice::<Value>(header)
                .ok()
                .and_then(|value| value.get("id").and_then(Value::as_u64));
            if let Some(id) = id {
                send_response(
                    tx,
                    ResponseFrame::host_error(
                        id,
                        HostError::new(ErrorCode::InvalidArgument, message),
                    ),
                    &[],
                );
            }
            return;
        }
    };
    let payload = &bytes[layout.payload_start..];
    process_request(state, connection_id, tx, frame, payload);
}

// 处理一条已解析的请求头：校验令牌、挂接连接并分派到插件方法表。
fn process_request(
    state: &Arc<ServerState>,
    connection_id: PageConnectionId,
    tx: &UnboundedSender<Vec<u8>>,
    frame: RequestFrame,
    payload: &[u8],
) {
    // 第一道与第二道门：Host 已由中间件校验，这里查令牌表识别身份。
    let identity = match state.authenticate(&frame.token) {
        Some(value) => value,
        None => {
            state.logger.log_system(
                "warn",
                None,
                None,
                "ws.auth",
                "PERMISSION_DENIED",
                Some("missing or invalid token"),
            );
            send_response(
                tx,
                ResponseFrame::host_error(
                    frame.id,
                    HostError::new(ErrorCode::PermissionDenied, "missing or invalid token"),
                ),
                &[],
            );
            return;
        }
    };
    if is_host_identity(&identity) {
        // 宿主令牌直达宿主方法表，不做授权判定；宿主请求不接受原始二进制载荷。
        state.register_host_connection(connection_id);
        if !payload.is_empty() {
            send_response(
                tx,
                ResponseFrame::host_error(
                    frame.id,
                    HostError::new(
                        ErrorCode::InvalidArgument,
                        "host method does not accept binary payload",
                    ),
                ),
                &[],
            );
            return;
        }
        match host::dispatch_host(state, frame.method.as_str(), frame.params) {
            Ok(result) => send_response(tx, ResponseFrame::ok(frame.id, result), &[]),
            Err(error) => {
                let host_error = host::host_error_from(error);
                state.logger.log_system(
                    "error",
                    None,
                    None,
                    frame.method.as_str(),
                    &error_code_text(host_error.code),
                    Some(host_error.message.as_str()),
                );
                send_response(tx, ResponseFrame::host_error(frame.id, host_error), &[]);
            }
        }
        return;
    }
    let Some(domain) = identity.domain() else {
        send_response(
            tx,
            ResponseFrame::host_error(
                frame.id,
                HostError::new(ErrorCode::Internal, "token identity is incomplete"),
            ),
            &[],
        );
        return;
    };
    // 令牌有效才把连接挂到实例上；连接本身不做身份绑定。
    {
        let mut instances = match state.instances.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        instances.add_connection(&domain, connection_id);
    }
    let RequestFrame {
        id,
        token: _,
        method,
        params,
    } = frame;
    let result = dispatch_plugin(
        state,
        connection_id,
        &identity,
        method.as_str(),
        params,
        payload,
    );
    match result {
        Ok(output) => {
            send_response(
                tx,
                ResponseFrame::ok(id, output.result),
                output.payload.as_deref().unwrap_or(&[]),
            );
        }
        Err(error) => {
            let plugin_error = plugin_error_from(error);
            log_api_error(state, &identity, method.as_str(), &plugin_error);
            send_response(tx, ResponseFrame::plugin_error(id, plugin_error), &[]);
        }
    }
}

// 把错误码序列化成稳定的 SCREAMING_SNAKE_CASE 文本，供日志字段使用。
fn error_code_text(code: ErrorCode) -> String {
    match serde_json::to_value(code) {
        Ok(Value::String(text)) => text,
        _ => "INTERNAL".to_string(),
    }
}

// 每条返回给插件的错误都记系统日志，排查不依赖终端输出。
fn log_api_error(state: &ServerState, identity: &TokenIdentity, method: &str, error: &PluginError) {
    let plugin_id = identity.plugin_id();
    state.logger.log_system(
        "error",
        identity.workspace_id.as_ref(),
        plugin_id.as_ref(),
        method,
        &error_code_text(error.code),
        Some(error.message.as_str()),
    );
}

// 插件方法表：按 method 名分派内部握手、心跳、事件与 storage 处理。
fn dispatch_plugin(
    state: &Arc<ServerState>,
    connection_id: PageConnectionId,
    identity: &TokenIdentity,
    method: &str,
    params: Value,
    payload: &[u8],
) -> anyhow::Result<DispatchOutput> {
    let workspace_id = match &identity.workspace_id {
        Some(value) => value.clone(),
        None => {
            return Err(CogxError::invalid_argument("plugin token missing workspace id").into());
        }
    };
    let plugin_id = match identity.plugin_id() {
        Some(value) => value,
        None => {
            return Err(CogxError::invalid_argument("plugin token missing plugin id").into());
        }
    };
    let domain = match identity.domain() {
        Some(value) => value,
        None => {
            return Err(CogxError::invalid_argument("plugin token missing domain").into());
        }
    };
    if !payload.is_empty() && method != "storage.write" {
        return Err(CogxError::invalid_argument(
            "binary payload is only supported by storage.write",
        )
        .into());
    }
    match method {
        "internal.ready" => Ok(DispatchOutput::json(handle_ready(
            state,
            connection_id,
            &domain,
            &workspace_id,
            &plugin_id,
            params,
        )?)),
        "internal.page_ready" => Ok(DispatchOutput::json(handle_page_ready(
            state,
            &domain,
            &workspace_id,
            &plugin_id,
        )?)),
        "internal.page_state" => Ok(DispatchOutput::json(handle_page_state(
            state,
            connection_id,
            params,
        )?)),
        "internal.pong" => Ok(DispatchOutput::json(handle_pong(
            state,
            connection_id,
            params,
        )?)),
        "events.on" => Ok(DispatchOutput::json(handle_events_on(
            state,
            connection_id,
            &workspace_id,
            &plugin_id,
            params,
        )?)),
        "events.off" => Ok(DispatchOutput::json(handle_events_off(
            state,
            connection_id,
            params,
        )?)),
        "events.emit" => Ok(DispatchOutput::json(handle_events_emit(
            state,
            &workspace_id,
            &plugin_id,
            params,
        )?)),
        "storage.read" => handle_storage_read(state, &workspace_id, &plugin_id, params),
        "storage.write" => handle_storage_write(state, &workspace_id, &plugin_id, params, payload),
        "storage.list" => handle_storage_list(state, &workspace_id, &plugin_id, params),
        "storage.delete" => handle_storage_delete(state, &workspace_id, &plugin_id, params),
        "storage.usage" => handle_storage_usage(state, &workspace_id, &plugin_id),
        other => Err(CogxError::new(
            ErrorCode::NotSupported,
            format!("method not supported: {other}"),
        )
        .into()),
    }
}

// 把内部分发错误映射成插件错误结构；未知错误统一收口为 INTERNAL。
fn plugin_error_from(error: anyhow::Error) -> PluginError {
    match error.downcast::<CogxError>() {
        Ok(cogx) => PluginError::new(cogx.code, cogx.message, None),
        Err(other) => PluginError::new(ErrorCode::Internal, other.to_string(), None),
    }
}

// 把响应头与原始载荷编码成二进制帧并投递到连接发送通道；连接已断开时丢弃。
fn send_response(tx: &UnboundedSender<Vec<u8>>, frame: ResponseFrame, payload: &[u8]) {
    let header = match serde_json::to_string(&frame) {
        Ok(value) => value,
        Err(_) => return,
    };
    let bytes = match encode_frame(FrameKind::Response, &header, payload) {
        Ok(value) => value,
        Err(_) => return,
    };
    let _ = tx.send(bytes);
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
