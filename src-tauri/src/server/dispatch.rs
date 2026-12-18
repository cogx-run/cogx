// 插件 API 分发层：只处理身份识别、方法分流与业务逻辑，不关心 WebSocket 细节。

use std::sync::Arc;

use cogx_core::bus::resolve_targets;
use cogx_core::bus::MAX_EMIT_DATA_BYTES;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::EventName;
use cogx_core::contract::HostError;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginError;
use cogx_core::contract::PluginId;
use cogx_core::contract::PushFrame;
use cogx_core::contract::RequestFrame;
use cogx_core::contract::ResponseFrame;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::TokenIdentity;
use cogx_core::time::elapsed_ms_since;
use cogx_core::time::now_unix_ms;
use cogx_core::CogxError;
use serde::Deserialize;
use serde::Serialize;
use serde_json::json;
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use super::auth::is_host_identity;
use crate::state::ServerState;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EventsOnParams {
    id: u64,
    #[serde(default)]
    callback_id: Option<u64>,
    events: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EventsOffParams {
    id: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct EventsEmitParams {
    event: String,
    #[serde(default)]
    data: Option<Value>,
    #[serde(default)]
    targets: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ReadyParams {
    #[serde(default)]
    top: Option<bool>,
    #[serde(default)]
    visible: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PageStateParams {
    visible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PongParams {
    seq: u64,
    #[serde(default)]
    visible: Option<bool>,
}

/// 处理一条已解析的请求帧：校验令牌、挂接连接并分派到插件方法表。
pub(crate) fn process_request(
    state: &Arc<ServerState>,
    connection_id: PageConnectionId,
    tx: &UnboundedSender<String>,
    raw: &str,
) {
    let frame: RequestFrame = match serde_json::from_str(raw) {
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
            let id = serde_json::from_str::<Value>(raw)
                .ok()
                .and_then(|value| value.get("id").and_then(Value::as_u64));
            if let Some(id) = id {
                send_response(
                    tx,
                    ResponseFrame::host_error(
                        id,
                        HostError::new(ErrorCode::InvalidArgument, message),
                    ),
                );
            }
            return;
        }
    };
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
            );
            return;
        }
    };
    let workspace_id = identity.workspace_id.clone();
    let plugin_id = identity.plugin_id();
    if is_host_identity(&identity) {
        let message = format!("method not supported: {}", frame.method);
        state.logger.log_system(
            "warn",
            workspace_id.as_ref(),
            plugin_id.as_ref(),
            frame.method.as_str(),
            "NOT_SUPPORTED",
            Some(message.as_str()),
        );
        send_response(
            tx,
            ResponseFrame::host_error(
                frame.id,
                HostError::new(ErrorCode::NotSupported, message),
            ),
        );
        return;
    }
    let Some(domain) = identity.domain() else {
        send_response(
            tx,
            ResponseFrame::host_error(
                frame.id,
                HostError::new(ErrorCode::Internal, "token identity is incomplete"),
            ),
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
    let result = dispatch_plugin(state, connection_id, &identity, method.as_str(), params);
    match result {
        Ok(value) => send_response(tx, ResponseFrame::ok(id, value)),
        Err(error) => {
            let plugin_error = plugin_error_from(error);
            log_api_error(state, &identity, method.as_str(), &plugin_error);
            send_response(tx, ResponseFrame::plugin_error(id, plugin_error));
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
fn log_api_error(
    state: &ServerState,
    identity: &TokenIdentity,
    method: &str,
    error: &PluginError,
) {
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

// 插件方法表：按 method 名分派内部握手、心跳与事件相关处理。
fn dispatch_plugin(
    state: &Arc<ServerState>,
    connection_id: PageConnectionId,
    identity: &TokenIdentity,
    method: &str,
    params: Value,
) -> anyhow::Result<Value> {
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
    match method {
        "internal.ready" => handle_ready(
            state,
            connection_id,
            &domain,
            &workspace_id,
            &plugin_id,
            params,
        ),
        "internal.page_ready" => handle_page_ready(state, &domain, &workspace_id, &plugin_id),
        "internal.page_state" => handle_page_state(state, connection_id, params),
        "internal.pong" => handle_pong(state, connection_id, params),
        "events.on" => handle_events_on(
            state,
            connection_id,
            &workspace_id,
            &plugin_id,
            params,
        ),
        "events.off" => handle_events_off(state, connection_id, params),
        "events.emit" => handle_events_emit(state, &workspace_id, &plugin_id, params),
        other => Err(CogxError::new(
            ErrorCode::NotSupported,
            format!("method not supported: {other}"),
        )
        .into()),
    }
}

// 内部 ready 握手：首次将实例从 loading 切到 ready 并记录启动耗时；顶层页面登记心跳。
fn handle_ready(
    state: &ServerState,
    connection_id: PageConnectionId,
    domain: &str,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<Value> {
    let outcome = {
        let mut instances = match state.instances.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        instances.mark_ready(domain)?
    };
    if outcome.transitioned {
        let elapsed = elapsed_ms_since(outcome.started_at);
        state.logger.log_startup(
            "info",
            workspace_id,
            plugin_id,
            "cogx_api_ready",
            elapsed,
            None,
        );
    }
    let parsed: ReadyParams = serde_json::from_value(params).unwrap_or_default();
    if parsed.top.unwrap_or(true) {
        let visible = parsed.visible.unwrap_or(true);
        let mut tracker = match state.liveness.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tracker.register(connection_id, visible, now_unix_ms());
    }
    Ok(json!({ "ok": true }))
}

// 页面状态事件：显隐变化时暂停/恢复心跳基线，隐藏冻结不累计失败。
fn handle_page_state(
    state: &ServerState,
    connection_id: PageConnectionId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PageStateParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid internal.page_state params: {error}"))
    })?;
    let mut tracker = match state.liveness.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    tracker.set_visible(connection_id, parsed.visible, now_unix_ms());
    Ok(json!({ "ok": true }))
}

// 心跳回应：携带页面状态并只接受当前在途序号。
fn handle_pong(
    state: &ServerState,
    connection_id: PageConnectionId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PongParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid internal.pong params: {error}"))
    })?;
    let visible = parsed.visible.unwrap_or(true);
    let mut tracker = match state.liveness.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let accepted = tracker.record_pong(connection_id, parsed.seq, visible, now_unix_ms());
    Ok(json!({ "ok": accepted }))
}

// 页面 load 仅记录启动阶段一次；多页面插件后续导航不再重复写启动日志。
fn handle_page_ready(
    state: &ServerState,
    domain: &str,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> anyhow::Result<Value> {
    let (started_at, first_record) = {
        let mut instances = match state.instances.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let started_at = match instances.lookup_by_domain(domain) {
            Some(instance) => instance.started_at,
            None => {
                return Err(CogxError::not_found("instance not found").into());
            }
        };
        let first = instances.mark_page_ready(domain)?;
        (started_at, first)
    };
    if !first_record {
        return Ok(json!({ "ok": true }));
    }
    let elapsed = elapsed_ms_since(started_at);
    if elapsed > 10_000 {
        state.logger.log_startup(
            "warn",
            workspace_id,
            plugin_id,
            "page_ready",
            elapsed,
            Some("slow page load"),
        );
    } else {
        state
            .logger
            .log_startup("info", workspace_id, plugin_id, "page_ready", elapsed, None);
    }
    Ok(json!({ "ok": true }))
}

// 登记事件订阅：订阅挂在当前页面连接上，id 由页面生成并在重连后保持不变。
fn handle_events_on(
    state: &ServerState,
    connection_id: PageConnectionId,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: EventsOnParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid events.on params: {error}"))
    })?;
    let mut events: Vec<EventName> = Vec::new();
    for item in &parsed.events {
        events.push(EventName::parse(item)?);
    }
    let callback_id = match parsed.callback_id {
        Some(value) => value,
        None => parsed.id,
    };
    {
        let mut bus = match state.bus.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        bus.subscribe(
            connection_id,
            workspace_id.clone(),
            plugin_id.clone(),
            parsed.id,
            callback_id,
            events,
        )?;
    }
    Ok(json!({ "id": parsed.id }))
}

// 解绑当前连接上的指定订阅；不存在的 id 保持幂等成功。
fn handle_events_off(
    state: &ServerState,
    connection_id: PageConnectionId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: EventsOffParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid events.off params: {error}"))
    })?;
    let mut bus = match state.bus.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    bus.unsubscribe(connection_id, parsed.id);
    Ok(json!({ "ok": true }))
}

// 校验事件名与载荷上限，按工作区解析目标插件；推送帧只序列化一次再分发。
fn handle_events_emit(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: EventsEmitParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid events.emit params: {error}"))
    })?;
    let event = EventName::parse_for_emit(&parsed.event)?;
    let data = match parsed.data {
        Some(value) => value,
        None => Value::Null,
    };
    let data_bytes = serde_json::to_vec(&data)?;
    if data_bytes.len() > MAX_EMIT_DATA_BYTES {
        return Err(CogxError::new(
            ErrorCode::TooLarge,
            "emit data exceeds 1 MB",
        )
        .into());
    }
    let running_ids = {
        let instances = match state.instances.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        instances.running_plugin_ids(workspace_id)
    };
    let recipients = match parsed.targets {
        Some(patterns) if !patterns.is_empty() => {
            // 来源解析失败直接报错上抛，由分发层记录日志并返回插件错误。
            let source = plugin_id.source()?;
            let resolution = resolve_targets(&patterns, &source, &running_ids)?;
            if !resolution.missing.is_empty() {
                let message = format!(
                    "target plugins not running: {}",
                    resolution.missing.join(", ")
                );
                return Err(CogxError::not_found(message).into());
            }
            resolution.recipients
        }
        _ => running_ids,
    };
    let connections = {
        let bus = match state.bus.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        bus.subscribed_connections(&event, workspace_id, &recipients)
    };
    let push = PushFrame {
        event,
        sender: Some(plugin_id.clone()),
        data,
    };
    let text = serde_json::to_string(&push)?;
    for connection in connections {
        state.send_text(connection, text.clone());
    }
    Ok(json!({ "ok": true }))
}

// 把内部分发错误映射成插件错误结构；未知错误统一收口为 INTERNAL。
fn plugin_error_from(error: anyhow::Error) -> PluginError {
    match error.downcast::<CogxError>() {
        Ok(cogx) => PluginError::new(cogx.code, cogx.message, None),
        Err(other) => PluginError::new(ErrorCode::Internal, other.to_string(), None),
    }
}

// 序列化响应帧并投递到连接发送通道；连接已断开时丢弃。
fn send_response(tx: &UnboundedSender<String>, frame: ResponseFrame) {
    let text = match serde_json::to_string(&frame) {
        Ok(value) => value,
        Err(_) => return,
    };
    if tx.send(text).is_err() {
        // 连接已断开，丢弃响应。
    }
}

#[cfg(test)]
mod tests {
    use super::plugin_error_from;
    use cogx_core::contract::ErrorCode;
    use cogx_core::CogxError;

    #[test]
    fn plugin_error_from_preserves_cogx_error_code_and_message() {
        let error: anyhow::Error = CogxError::new(ErrorCode::NotFound, "missing target").into();
        let mapped = plugin_error_from(error);
        assert_eq!(mapped.code, ErrorCode::NotFound);
        assert_eq!(mapped.message, "missing target");
        assert_eq!(mapped.action_url, None);
    }

    #[test]
    fn plugin_error_from_maps_unknown_error_to_internal() {
        let error = anyhow::anyhow!("unexpected failure");
        let mapped = plugin_error_from(error);
        assert_eq!(mapped.code, ErrorCode::Internal);
        assert_eq!(mapped.message, "unexpected failure");
        assert_eq!(mapped.action_url, None);
    }

    #[test]
    fn plugin_error_from_maps_invalid_argument() {
        let error: anyhow::Error =
            CogxError::new(ErrorCode::InvalidArgument, "bad params").into();
        let mapped = plugin_error_from(error);
        assert_eq!(mapped.code, ErrorCode::InvalidArgument);
        assert_eq!(mapped.message, "bad params");
    }
}
