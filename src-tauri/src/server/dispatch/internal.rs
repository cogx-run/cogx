// 内部生命周期与状态同步方法分派：ready、page_ready、page_state。

use cogx_core::CogxError;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::WorkspaceId;
use cogx_core::liveness::ReportedPageState;
use cogx_core::time::elapsed_ms_since;
use cogx_core::time::now_unix_ms;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;
use crate::window::WindowRequest;

/// `internal.ready` 入参：页面可见性、焦点、readyState 与是否顶层。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ReadyParams {
    #[serde(default)]
    top: Option<bool>,
    #[serde(default)]
    visible: Option<bool>,
    #[serde(default)]
    focused: Option<bool>,
    #[serde(default)]
    ready_state: Option<String>,
}

/// `internal.page_state` 入参：页面显隐、焦点与文档状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PageStateParams {
    visible: bool,
    #[serde(default)]
    top: Option<bool>,
    #[serde(default)]
    focused: Option<bool>,
    #[serde(default)]
    ready_state: Option<String>,
}

// 把入参里的可选状态字段补成完整快照。
fn page_state_from_options(
    visible: bool,
    top: Option<bool>,
    focused: Option<bool>,
    ready_state: Option<String>,
) -> ReportedPageState {
    ReportedPageState {
        visible,
        focused: focused.unwrap_or(true),
        ready_state: ready_state.unwrap_or_else(|| "complete".to_string()),
        top: top.unwrap_or(true),
    }
}

/// `internal.start_dragging`：Solo 窗口拖拽区请求宿主开始拖动；Dock iframe 直接忽略。
pub(super) fn handle_start_dragging(state: &ServerState, domain: &str) -> anyhow::Result<Value> {
    let instance = {
        let tokens = match state.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.lookup_by_domain(domain)
    };
    let Some(instance) = instance else {
        return Err(CogxError::not_found("plugin instance not found").into());
    };
    if instance.plugin_mode == Some(PluginMode::Solo)
        && let Some(window_label) = instance.window_label.clone()
        && !window_label.starts_with("weblet-")
    {
        state.request_window(crate::window::WindowRequest::StartDragging { window_label });
    }
    Ok(json!({ "ok": true }))
}

/// `internal.open_devtools`：打开承载当前插件实例的 Webview 开发人员工具。
///
/// Dock 形态打开工作区主窗工具（iframe 在其中），Solo 形态打开对应小窗工具。
pub(super) fn handle_open_devtools(state: &ServerState, domain: &str) -> anyhow::Result<Value> {
    let instance = {
        let tokens = match state.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.lookup_by_domain(domain)
    };
    let Some(instance) = instance else {
        return Err(CogxError::not_found("plugin instance not found").into());
    };
    let Some(window_label) = instance.window_label.clone() else {
        return Err(CogxError::not_found("plugin instance window not found").into());
    };
    state.request_window(WindowRequest::OpenDevTools { window_label });
    Ok(json!({ "ok": true }))
}

// 内部 ready 握手：首次将实例从 loading 切到 ready 并记录启动耗时；顶层页面登记心跳。
pub(super) fn handle_ready(
    state: &std::sync::Arc<ServerState>,
    connection_id: PageConnectionId,
    domain: &str,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<Value> {
    let outcome = {
        let mut tokens = match state.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.mark_ready(domain)?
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
        state.notify_plugin_ready_for_batch(workspace_id, plugin_id);
        state.spawn_memory_estimate(domain);
    }
    let parsed: ReadyParams = serde_json::from_value(params).unwrap_or_default();
    let state_snapshot = page_state_from_options(
        parsed.visible.unwrap_or(true),
        parsed.top,
        parsed.focused,
        parsed.ready_state,
    );
    if state_snapshot.top {
        let now = now_unix_ms();
        let mut tracker = match state.page_states.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tracker.register(connection_id, state_snapshot, now);
    }
    // 不论顶层还是 Dock iframe，页面 ready 后都按当前插件状态推送生效注入包。
    crate::injection::push_injections_for_ready(
        state.as_ref(),
        connection_id,
        workspace_id,
        plugin_id,
        domain,
    );
    Ok(json!({
        "ok": true,
        "state_sync_interval_ms": state.state_sync_interval_ms,
    }))
}

// 页面状态同步：刷新最近同步时间并保存显隐、焦点与文档状态；隐藏期间暂停超时判定。
pub(super) fn handle_page_state(
    state: &ServerState,
    connection_id: PageConnectionId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PageStateParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid internal.page_state params: {error}"))
    })?;
    let state_snapshot = page_state_from_options(
        parsed.visible,
        parsed.top,
        parsed.focused,
        parsed.ready_state,
    );
    let now = now_unix_ms();
    let mut tracker = match state.page_states.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    tracker.record_state(connection_id, state_snapshot, now);
    Ok(json!({ "ok": true }))
}

// 页面 load 仅记录启动阶段一次；多页面插件后续导航不再重复写启动日志。
pub(super) fn handle_page_ready(
    state: &ServerState,
    domain: &str,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> anyhow::Result<Value> {
    let (started_at, first_record) = {
        let mut tokens = match state.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let started_at = match tokens.lookup_by_domain(domain) {
            Some(instance) => instance.started_at.unwrap_or_else(now_unix_ms),
            None => {
                return Err(CogxError::not_found("instance not found").into());
            }
        };
        let first = tokens.mark_page_ready(domain)?;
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
