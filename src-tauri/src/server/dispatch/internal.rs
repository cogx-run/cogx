// 内部生命周期与心跳方法分派：ready、page_ready、page_state、pong。

use cogx_core::CogxError;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::WorkspaceId;
use cogx_core::time::elapsed_ms_since;
use cogx_core::time::now_unix_ms;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;
use crate::window::WindowRequest;

/// `internal.ready` 入参：是否顶层页面与当前是否可见。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ReadyParams {
    #[serde(default)]
    top: Option<bool>,
    #[serde(default)]
    visible: Option<bool>,
}

/// `internal.page_state` 入参：页面显隐状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PageStateParams {
    visible: bool,
}

/// `internal.pong` 入参：心跳序号与页面显隐状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PongParams {
    seq: u64,
    #[serde(default)]
    visible: Option<bool>,
}

/// `internal.start_dragging`：Solo 窗口拖拽区请求宿主开始拖动；Dock iframe 直接忽略。
pub(super) fn handle_start_dragging(state: &ServerState, domain: &str) -> anyhow::Result<Value> {
    let instance = {
        let instances = match state.instances.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        instances.lookup_by_domain(domain).cloned()
    };
    let Some(instance) = instance else {
        return Err(CogxError::not_found("plugin instance not found").into());
    };
    if instance.mode == PluginMode::Solo {
        state.request_window(crate::window::WindowRequest::StartDragging {
            window_label: instance.window_label.clone(),
        });
    }
    Ok(json!({ "ok": true }))
}

/// `internal.open_devtools`：打开承载当前插件实例的 Webview 开发人员工具。
///
/// Dock 形态打开工作区主窗工具（iframe 在其中），Solo 形态打开对应小窗工具。
pub(super) fn handle_open_devtools(state: &ServerState, domain: &str) -> anyhow::Result<Value> {
    let instance = {
        let instances = match state.instances.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        instances.lookup_by_domain(domain).cloned()
    };
    let Some(instance) = instance else {
        return Err(CogxError::not_found("plugin instance not found").into());
    };
    state.request_window(WindowRequest::OpenDevTools {
        window_label: instance.window_label.clone(),
    });
    Ok(json!({ "ok": true }))
}

// 内部 ready 握手：首次将实例从 loading 切到 ready 并记录启动耗时；顶层页面登记心跳。
pub(super) fn handle_ready(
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
pub(super) fn handle_page_state(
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
pub(super) fn handle_pong(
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
pub(super) fn handle_page_ready(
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
