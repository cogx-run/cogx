// 事件 API 分派：订阅、解绑、广播与目标解析。

use cogx_core::CogxError;
use cogx_core::RateDecision;
use cogx_core::bus::MAX_EMIT_DATA_BYTES;
use cogx_core::bus::resolve_targets;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::EventName;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginId;
use cogx_core::contract::PushFrame;
use cogx_core::contract::WorkspaceId;
use cogx_core::rate_limit::EMIT_RULE;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;

/// `events.on` 入参：订阅 id、可选回调 id 与事件名列表。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct EventsOnParams {
    id: u64,
    #[serde(default)]
    callback_id: Option<u64>,
    events: Vec<String>,
}

/// `events.off` 入参：待解绑的订阅 id。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct EventsOffParams {
    id: u64,
}

/// `events.emit` 入参：事件名、可选数据、数据类型与可选目标模式列表。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct EventsEmitParams {
    event: String,
    #[serde(default)]
    data: Option<Value>,
    #[serde(default)]
    data_type: Option<String>,
    #[serde(default)]
    targets: Option<Vec<String>>,
}

// 登记事件订阅：订阅挂在当前页面连接上，id 由页面生成并在重连后保持不变。
pub(super) fn handle_events_on(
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
        events.push(EventName::parse_for_subscribe(item)?);
    }
    let callback_id = match parsed.callback_id {
        Some(value) => value,
        None => parsed.id,
    };
    {
        let mut bus = state
            .bus
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
pub(super) fn handle_events_off(
    state: &ServerState,
    connection_id: PageConnectionId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: EventsOffParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid events.off params: {error}"))
    })?;
    let mut bus = state
        .bus
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    bus.unsubscribe(connection_id, parsed.id);
    Ok(json!({ "ok": true }))
}

// 校验事件名与载荷上限，按工作区解析目标插件；推送帧只序列化一次再分发。
pub(super) fn handle_events_emit(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
    payload: &[u8],
) -> anyhow::Result<Value> {
    let parsed: EventsEmitParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid events.emit params: {error}"))
    })?;
    let event = EventName::parse_for_emit(&parsed.event)?;
    let data_type = parsed.data_type.as_deref().unwrap_or("json");
    let (data, binary, payload_bytes): (Value, bool, Vec<u8>) = match data_type {
        "binary" => {
            if parsed.data.is_some() {
                return Err(CogxError::invalid_argument(
                    "emit binary data must not carry json data",
                )
                .into());
            }
            if payload.len() > MAX_EMIT_DATA_BYTES {
                return Err(CogxError::new(ErrorCode::TooLarge, "emit data exceeds 1 MB").into());
            }
            (Value::Null, true, payload.to_vec())
        }
        "json" => {
            if !payload.is_empty() {
                return Err(CogxError::invalid_argument(
                    "emit json data must not carry binary payload",
                )
                .into());
            }
            let data = match parsed.data {
                Some(value) => value,
                None => Value::Null,
            };
            let data_bytes = serde_json::to_vec(&data)?;
            if data_bytes.len() > MAX_EMIT_DATA_BYTES {
                return Err(CogxError::new(ErrorCode::TooLarge, "emit data exceeds 1 MB").into());
            }
            (data, false, Vec::new())
        }
        other => {
            return Err(CogxError::invalid_argument(format!(
                "unsupported emit data_type: {other}"
            ))
            .into());
        }
    };
    let decision = state.check_rate_limit(workspace_id, plugin_id, "emit", EMIT_RULE);
    if let RateDecision::RateLimited { first_in_window } = decision {
        state.log_rate_limited(
            workspace_id,
            plugin_id,
            "emit",
            "limit=100 window=1s",
            first_in_window,
        );
        return Err(CogxError::new(
            ErrorCode::RateLimited,
            "emit rate limit exceeded: at most 100 per second",
        )
        .into());
    }
    let running_ids = {
        let tokens = state
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        tokens.running_plugin_ids(workspace_id)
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
        let bus = state
            .bus
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        bus.subscribed_connections(&event, workspace_id, &recipients)
    };
    let push = PushFrame {
        event,
        sender: plugin_id.as_str().to_string(),
        data,
        binary,
    };
    let encoded = push.encode_frame(&payload_bytes)?;
    for connection in connections {
        state.send_frame(connection, encoded.clone());
    }
    Ok(json!({ "ok": true }))
}
