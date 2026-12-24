// 定时器 API 分派：注册与取消绑定到当前页面连接，校验参数后转交宿主计时服务。

use cogx_core::CogxError;
use cogx_core::TimerKind;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;

/// `timer.every` / `timer.after` 入参。
#[derive(Debug, Deserialize)]
struct TimerDelayParams {
    id: u64,
    ms: u64,
}

/// `timer.at` 入参。
#[derive(Debug, Deserialize)]
struct TimerAtParams {
    id: u64,
    time: i64,
}

/// `timer.clear` 入参。
#[derive(Debug, Deserialize)]
struct TimerClearParams {
    id: u64,
}

/// 解析并注册 `timer.every`。
pub(super) async fn handle_timer_every(
    state: &ServerState,
    connection_id: PageConnectionId,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    domain: &str,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: TimerDelayParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid timer.every params: {error}"))
    })?;
    register_timer(
        state,
        connection_id,
        workspace_id,
        plugin_id,
        domain,
        parsed.id,
        TimerKind::Every { ms: parsed.ms },
    )?;
    Ok(json!({ "id": parsed.id }))
}

/// 解析并注册 `timer.after`。
pub(super) async fn handle_timer_after(
    state: &ServerState,
    connection_id: PageConnectionId,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    domain: &str,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: TimerDelayParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid timer.after params: {error}"))
    })?;
    register_timer(
        state,
        connection_id,
        workspace_id,
        plugin_id,
        domain,
        parsed.id,
        TimerKind::After { ms: parsed.ms },
    )?;
    Ok(json!({ "id": parsed.id }))
}

/// 解析并注册 `timer.at`。
pub(super) async fn handle_timer_at(
    state: &ServerState,
    connection_id: PageConnectionId,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    domain: &str,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: TimerAtParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid timer.at params: {error}"))
    })?;
    register_timer(
        state,
        connection_id,
        workspace_id,
        plugin_id,
        domain,
        parsed.id,
        TimerKind::At {
            time_ms: parsed.time,
        },
    )?;
    Ok(json!({ "id": parsed.id }))
}

/// 取消当前页面连接上的定时器；不存在的 id 幂等成功。
pub(super) async fn handle_timer_clear(
    state: &ServerState,
    connection_id: PageConnectionId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: TimerClearParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid timer.clear params: {error}"))
    })?;
    let timers = require_timers(state)?;
    let _ = timers.clear(connection_id, parsed.id);
    Ok(json!({ "ok": true }))
}

// 取出计时服务；未启动时按内部错误返回。
fn require_timers(
    state: &ServerState,
) -> anyhow::Result<std::sync::Arc<cogx_core::runtime::timer::TimerService>> {
    match &state.timers() {
        Some(value) => Ok(std::sync::Arc::clone(value)),
        None => Err(CogxError::internal("timer service is not available").into()),
    }
}

// 统一注册入口，把内核错误（例如 TOO_MANY）透传给分派层。
#[allow(clippy::too_many_arguments)]
fn register_timer(
    state: &ServerState,
    connection_id: PageConnectionId,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    domain: &str,
    id: u64,
    kind: TimerKind,
) -> anyhow::Result<()> {
    let timers = require_timers(state)?;
    timers.register(
        connection_id,
        workspace_id.clone(),
        plugin_id.clone(),
        domain,
        id,
        kind,
    )
}
