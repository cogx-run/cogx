// 插件 API 分发层：帧解析、身份识别、方法分流与统一响应编码。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::FrameKind;
use cogx_core::contract::HostError;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::RequestFrame;
use cogx_core::contract::ResponseFrame;
use cogx_core::contract::encode_frame;
use cogx_core::contract::parse_frame_layout;
use cogx_core::identity::Token;
use cogx_core::identity::TokenIdentity;
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use self::auth::handle_request_auth;
use self::events::handle_events_emit;
use self::events::handle_events_off;
use self::events::handle_events_on;
use self::fetch::handle_fetch;
use self::internal::handle_open_devtools;
use self::internal::handle_page_ready;
use self::internal::handle_page_state;
use self::internal::handle_ready;
use self::internal::handle_start_dragging;
use self::notify::handle_confirm;
use self::notify::handle_notify;
use self::open_url::handle_open_url;
use self::plugin::handle_plugin_exit;
use self::plugin::handle_plugin_run;
use self::storage::handle_storage_delete;
use self::storage::handle_storage_list;
use self::storage::handle_storage_read;
use self::storage::handle_storage_usage;
use self::storage::handle_storage_write;
use self::timer::handle_timer_after;
use self::timer::handle_timer_at;
use self::timer::handle_timer_clear;
use self::timer::handle_timer_every;
use self::workspace::handle_workspace_delete;
use self::workspace::handle_workspace_list;
use self::workspace::handle_workspace_read;
use self::workspace::handle_workspace_write;
use crate::host;
use crate::state::ServerState;

mod auth;
mod events;
mod fetch;
mod file_params;
mod internal;
mod notify;
mod open_url;
mod plugin;
mod storage;
mod timer;
mod weblet;
mod workspace;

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

/// 与传输无关的请求处理结果：响应帧加可选原始载荷，由传输层自行编码发送。
pub(crate) struct RequestResponse {
    /// 响应帧头。
    pub(crate) frame: ResponseFrame,
    /// 响应原始载荷；纯文本响应为空。
    pub(crate) payload: Vec<u8>,
}

impl RequestResponse {
    /// 构造无载荷响应。
    fn empty(frame: ResponseFrame) -> Self {
        Self {
            frame,
            payload: Vec::new(),
        }
    }
}

/// 处理一条二进制 WS 消息：解析帧并交给与传输无关的请求入口，结果写回连接发送通道。
pub(crate) async fn process_binary_message(
    state: &Arc<ServerState>,
    connection_id: PageConnectionId,
    tx: &UnboundedSender<Vec<u8>>,
    bytes: Vec<u8>,
) {
    if let Some(response) = process_binary_request(state, connection_id, bytes, "ws", None).await {
        let _ = tx.send(response);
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
            state.logger.log_system(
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
        state.logger.log_system(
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
            state.logger.log_system(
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
    encode_response_frame(response.frame, &response.payload)
}

/// 与传输无关的请求处理入口：校验令牌、挂接连接并分派宿主/插件方法表。
///
/// WS 与 Tauri IPC 都只需解析出自己的 `RequestFrame` 与原始载荷后调用这里，
/// 再把返回的响应帧按各自传输方式发回；业务层不感知下层传输。
pub(crate) async fn handle_request(
    state: &Arc<ServerState>,
    connection_id: PageConnectionId,
    frame: RequestFrame,
    payload: &[u8],
    transport: &str,
) -> RequestResponse {
    // 第一道与第二道门：Host 已由中间件校验，这里查令牌表识别身份。
    let identity = match state.authenticate(&frame.token) {
        Some(value) => value,
        None => {
            if state.is_token_ended(&frame.token) {
                return RequestResponse::empty(ResponseFrame::error(
                    frame.id,
                    HostError::new(ErrorCode::NotFound, "plugin instance has ended"),
                ));
            }
            let auth_event = format!("{transport}.auth");
            state.logger.log_system(
                "warn",
                None,
                None,
                auth_event.as_str(),
                "PERMISSION_DENIED",
                Some("missing or invalid token"),
            );
            return RequestResponse::empty(ResponseFrame::error(
                frame.id,
                HostError::new(ErrorCode::PermissionDenied, "missing or invalid token"),
            ));
        }
    };
    if identity.is_host_window() {
        // 宿主窗口令牌按作用域进入宿主方法表；宿主请求不接受原始二进制载荷。
        state.register_host_connection(connection_id, &identity);
        if !payload.is_empty() {
            return RequestResponse::empty(ResponseFrame::error(
                frame.id,
                HostError::new(
                    ErrorCode::InvalidArgument,
                    "host method does not accept binary payload",
                ),
            ));
        }
        return match host::dispatch_host(state, &identity, frame.method.as_str(), frame.params)
            .await
        {
            Ok(result) => RequestResponse::empty(ResponseFrame::ok(frame.id, result)),
            Err(error) => {
                let host_error = host::host_error_from(error);
                state.logger.log_system(
                    log_level_for_error(host_error.code),
                    None,
                    None,
                    frame.method.as_str(),
                    host_error.code.as_str(),
                    Some(host_error.message.as_str()),
                );
                RequestResponse::empty(ResponseFrame::error(frame.id, host_error))
            }
        };
    }
    let Some(domain) = identity.domain() else {
        return RequestResponse::empty(ResponseFrame::error(
            frame.id,
            HostError::new(ErrorCode::Internal, "token identity is incomplete"),
        ));
    };
    // 令牌有效才把连接挂到实例上；连接本身不做身份绑定。
    {
        let mut tokens = state
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        tokens.add_connection(&domain, connection_id);
    }
    let RequestFrame {
        id,
        token: _,
        method,
        params,
    } = frame;
    let audit_target = audit_target_for(method.as_str(), &params);
    let is_internal = method.starts_with("internal.");
    let result = dispatch_plugin(
        state,
        connection_id,
        &identity,
        method.as_str(),
        params,
        payload,
    )
    .await;
    match result {
        Ok(output) => {
            // 审计只记录 window.cogx 公开 API 调用；内部握手与心跳不写审计日志。
            if !is_internal {
                let authorization = authorization_label(method.as_str(), None);
                log_api_audit(
                    state,
                    &identity,
                    method.as_str(),
                    "OK",
                    authorization,
                    &audit_target,
                    None,
                );
            }
            RequestResponse {
                frame: ResponseFrame::ok(id, output.result),
                payload: output.payload.unwrap_or_default(),
            }
        }
        Err(error) => {
            let plugin_error = plugin_error_from(error);
            // 限流拒绝已由分发方法按窗口聚合记录，这里不再逐条写审计日志。
            if plugin_error.code != ErrorCode::RateLimited && !is_internal {
                let authorization = authorization_label(method.as_str(), Some(plugin_error.code));
                log_api_audit(
                    state,
                    &identity,
                    method.as_str(),
                    plugin_error.code.as_str(),
                    authorization,
                    &audit_target,
                    Some((plugin_error.code, plugin_error.message.as_str())),
                );
            }
            RequestResponse::empty(ResponseFrame::error(id, plugin_error))
        }
    }
}

// 每条经宿主分发的插件 API 调用都写审计日志：成功与失败都记录，路径只保留文件名。
fn log_api_audit(
    state: &ServerState,
    identity: &TokenIdentity,
    method: &str,
    result: &str,
    authorization: &str,
    target: &str,
    error: Option<(ErrorCode, &str)>,
) {
    let plugin_id = identity.plugin_id();
    let level = match error {
        Some((code, _)) => log_level_for_error(code),
        None => "info",
    };
    let mut message = format!("target={target} auth={authorization}");
    if let Some((_, text)) = error {
        message.push_str(&format!(" error={text}"));
    }
    state.logger.log_system(
        level,
        identity.workspace_id.as_ref(),
        plugin_id.as_ref(),
        method,
        result,
        Some(message.as_str()),
    );
}

// 按错误码决定日志级别：调用方/业务拒绝记 warn，系统与环境故障记 error。
fn log_level_for_error(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::PermissionDenied
        | ErrorCode::NotFound
        | ErrorCode::InvalidArgument
        | ErrorCode::NotSupported
        | ErrorCode::TooLarge
        | ErrorCode::TooMany
        | ErrorCode::RateLimited => "warn",
        ErrorCode::Disconnected
        | ErrorCode::Timeout
        | ErrorCode::NetworkError
        | ErrorCode::Internal => "error",
    }
}

// 从入参提取审计目标：路径类 API 只保留文件名，fetch 只记主机名，避免日志泄露细节。
fn audit_target_for(method: &str, params: &Value) -> String {
    if method == "fetch" {
        let Some(raw) = params.get("url").and_then(Value::as_str) else {
            return "-".to_string();
        };
        return match reqwest::Url::parse(raw) {
            Ok(url) => url
                .host_str()
                .map(|host| host.to_ascii_lowercase())
                .unwrap_or_else(|| "-".to_string()),
            Err(_) => "-".to_string(),
        };
    }
    let is_path_api = method.starts_with("storage.") || method.starts_with("workspace.");
    if !is_path_api {
        return "-".to_string();
    }
    let Some(raw) = params.get("path").and_then(Value::as_str) else {
        return "-".to_string();
    };
    mask_audit_path(raw)
}

// 路径脱敏：只取最后一段文件名，空路径记 `(root)`，越界段记 `-`。
fn mask_audit_path(raw: &str) -> String {
    if raw.is_empty() {
        return "(root)".to_string();
    }
    let normalized = raw.replace('\\', "/");
    let mut last: Option<&str> = None;
    for segment in normalized.split('/') {
        if segment.is_empty() {
            continue;
        }
        last = Some(segment);
    }
    match last {
        Some(value) if value == "." || value == ".." => "-".to_string(),
        Some(value) => value.to_string(),
        None => "(root)".to_string(),
    }
}

// 授权判断文本：workspace.* 与 fetch 需要授权，被拒时记 denied，其余记 not_required。
fn authorization_label(method: &str, error_code: Option<ErrorCode>) -> &'static str {
    let needs_permission = method.starts_with("workspace.") || method == "fetch";
    if !needs_permission {
        return "not_required";
    }
    if error_code == Some(ErrorCode::PermissionDenied) {
        return "denied";
    }
    "allowed"
}

// 插件方法表：按 method 名分派内部握手、心跳、事件与 storage 处理。
async fn dispatch_plugin(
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
    let auth = match identity.auth.as_ref() {
        Some(value) => value,
        None => {
            return Err(CogxError::internal("plugin token missing auth snapshot").into());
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
    if !payload.is_empty()
        && method != "storage.write"
        && method != "workspace.write"
        && method != "fetch"
        && method != "events.emit"
    {
        return Err(CogxError::invalid_argument(
            "binary payload is only supported by storage.write, workspace.write, fetch and events.emit",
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
            params,
        )?)),
        "internal.page_state" => Ok(DispatchOutput::json(handle_page_state(
            state,
            connection_id,
            params,
        )?)),
        "internal.start_dragging" => {
            Ok(DispatchOutput::json(handle_start_dragging(state, &domain)?))
        }
        "internal.open_devtools" => Ok(DispatchOutput::json(handle_open_devtools(state, &domain)?)),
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
            payload,
        )?)),
        "storage.read" => handle_storage_read(state, &workspace_id, &plugin_id, params),
        "storage.write" => handle_storage_write(state, &workspace_id, &plugin_id, params, payload),
        "storage.list" => handle_storage_list(state, &workspace_id, &plugin_id, params),
        "storage.delete" => handle_storage_delete(state, &workspace_id, &plugin_id, params),
        "storage.usage" => handle_storage_usage(state, &workspace_id, &plugin_id, auth),
        "workspace.read" => handle_workspace_read(state, &workspace_id, auth, params),
        "workspace.write" => handle_workspace_write(state, &workspace_id, auth, params, payload),
        "workspace.list" => handle_workspace_list(state, &workspace_id, auth, params),
        "workspace.delete" => handle_workspace_delete(state, &workspace_id, auth, params),
        "timer.every" => Ok(DispatchOutput::json(handle_timer_every(
            state,
            connection_id,
            &workspace_id,
            &plugin_id,
            &domain,
            params,
        )?)),
        "timer.after" => Ok(DispatchOutput::json(handle_timer_after(
            state,
            connection_id,
            &workspace_id,
            &plugin_id,
            &domain,
            params,
        )?)),
        "timer.at" => Ok(DispatchOutput::json(handle_timer_at(
            state,
            connection_id,
            &workspace_id,
            &plugin_id,
            &domain,
            params,
        )?)),
        "timer.clear" => Ok(DispatchOutput::json(handle_timer_clear(
            state,
            connection_id,
            params,
        )?)),
        "internal.weblet_local_fetch" => weblet::handle_weblet_local_fetch(state, &domain, params),
        "notify" => Ok(DispatchOutput::json(handle_notify(
            state,
            &workspace_id,
            &plugin_id,
            params,
        )?)),
        "confirm" => handle_confirm(state, &workspace_id, &plugin_id, params)
            .await
            .map(DispatchOutput::json),
        "openUrl" => Ok(DispatchOutput::json(handle_open_url(
            state,
            &workspace_id,
            &plugin_id,
            params,
        )?)),
        "requestAuth" => Ok(DispatchOutput::json(handle_request_auth(
            state,
            &workspace_id,
            &plugin_id,
            params,
        )?)),
        "plugin.run" => Ok(DispatchOutput::json(handle_plugin_run(
            state,
            &workspace_id,
            &plugin_id,
            params,
        )?)),
        "plugin.exit" => Ok(DispatchOutput::json(handle_plugin_exit(
            state,
            &workspace_id,
            &plugin_id,
            &domain,
        )?)),
        "fetch" => handle_fetch(state, &workspace_id, &plugin_id, auth, params, payload).await,
        other => Err(CogxError::new(
            ErrorCode::NotSupported,
            format!("method not supported: {other}"),
        )
        .into()),
    }
}

// 把内部分发错误映射成统一错误载荷。
fn plugin_error_from(error: anyhow::Error) -> HostError {
    match error.downcast::<CogxError>() {
        Ok(cogx) => HostError::new(cogx.code, cogx.message),
        Err(other) => HostError::new(ErrorCode::Internal, other.to_string()),
    }
}

// 把响应头与原始载荷编码成二进制帧；序列化或编码失败返回 None。
fn encode_response_frame(frame: ResponseFrame, payload: &[u8]) -> Option<Vec<u8>> {
    let header = serde_json::to_string(&frame).ok()?;
    encode_frame(FrameKind::Response, &header, payload).ok()
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
