// 通知与确认 API 分派：参数校验、限流判定、窗口请求与挂起确认等待。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::RateDecision;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::rate_limit::CONFIRM_RULE;
use cogx_core::rate_limit::NOTIFY_RULE;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;
use tokio::sync::oneshot;

use crate::state::ServerState;
use crate::window::WindowRequest;
use cogx_core::runtime::state::notify::NotificationRecord;
use cogx_core::runtime::state::notify::PendingConfirm;

/// `notify` 入参：标题、正文与可选原样保存的数据。
#[derive(Debug, Deserialize)]
struct NotifyParams {
    title: String,
    body: String,
    #[serde(default)]
    data: Option<Value>,
}

/// `confirm` 入参：标题、正文与两个按钮文案。
#[derive(Debug, Deserialize)]
struct ConfirmParams {
    title: String,
    message: String,
    #[serde(default)]
    confirm_text: Option<String>,
    #[serde(default)]
    cancel_text: Option<String>,
}

/// 处理 `cogx.notify`：2 秒内合并为一次，每分钟最多 15 次，成功返回 `{ ok: true }`。
pub(super) fn handle_notify(
    state: &Arc<ServerState>,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: NotifyParams = serde_json::from_value(params)
        .map_err(|error| CogxError::invalid_argument(format!("invalid notify params: {error}")))?;
    let decision = state.check_rate_limit(workspace_id, plugin_id, "notify", NOTIFY_RULE);
    match decision {
        RateDecision::RateLimited { first_in_window } => {
            state.log_rate_limited(
                workspace_id,
                plugin_id,
                "notify",
                "limit=15 window=60s",
                first_in_window,
            );
            state.emit_rate_limit_alert(workspace_id, plugin_id, "notify");
            return Err(
                CogxError::new(ErrorCode::RateLimited, "notify rate limit exceeded").into(),
            );
        }
        RateDecision::Merge => return Ok(json!({ "ok": true })),
        RateDecision::Allow => {}
    }
    let notification_id = state.next_notification_id();
    let data = match parsed.data {
        Some(value) => value,
        None => Value::Null,
    };
    state.remember_notification(
        notification_id.clone(),
        NotificationRecord {
            workspace_id: workspace_id.clone(),
            plugin_id: plugin_id.clone(),
            data,
        },
    );
    let source_label = format!(
        "{} · {}",
        state.workspace_display_name(workspace_id),
        plugin_id.as_str()
    );
    state.request_window(WindowRequest::OpenNotification {
        notification_id,
        workspace_id: workspace_id.clone(),
        plugin_id: plugin_id.clone(),
        title: parsed.title,
        body: parsed.body,
        source_label,
        host_kind: None,
    });
    Ok(json!({ "ok": true }))
}

/// 处理 `cogx.confirm`：500 毫秒内拒绝、每分钟最多 30 次；等待用户应答并返回 `{ confirmed }`。
pub(super) async fn handle_confirm(
    state: &Arc<ServerState>,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ConfirmParams = serde_json::from_value(params)
        .map_err(|error| CogxError::invalid_argument(format!("invalid confirm params: {error}")))?;
    let decision = state.check_rate_limit(workspace_id, plugin_id, "confirm", CONFIRM_RULE);
    match decision {
        RateDecision::RateLimited { first_in_window } => {
            state.log_rate_limited(
                workspace_id,
                plugin_id,
                "confirm",
                "limit=30 window=60s interval=500ms",
                first_in_window,
            );
            return Err(
                CogxError::new(ErrorCode::RateLimited, "confirm rate limit exceeded").into(),
            );
        }
        RateDecision::Merge | RateDecision::Allow => {}
    }
    // 无窗口层（测试或无界面环境）时无法弹窗，直接按取消返回。
    if !state.has_window_layer() {
        return Ok(json!({ "confirmed": false }));
    }
    let request_id = state.next_notification_id();
    let (sender, receiver) = oneshot::channel();
    state.insert_pending_confirm(
        request_id.clone(),
        PendingConfirm {
            workspace_id: workspace_id.clone(),
            plugin_id: plugin_id.clone(),
            sender,
        },
    );
    let confirm_text = match parsed.confirm_text {
        Some(value) if !value.trim().is_empty() => value,
        _ => String::new(),
    };
    let cancel_text = match parsed.cancel_text {
        Some(value) if !value.trim().is_empty() => value,
        _ => String::new(),
    };
    let source_label = format!(
        "{} · {}",
        state.workspace_display_name(workspace_id),
        plugin_id.as_str()
    );
    state.request_window(WindowRequest::OpenConfirm {
        request_id,
        workspace_id: workspace_id.clone(),
        plugin_id: plugin_id.clone(),
        title: parsed.title,
        message: parsed.message,
        confirm_text,
        cancel_text,
        source_label,
        host_kind: None,
    });
    let confirmed = receiver.await.unwrap_or_default();
    Ok(json!({ "confirmed": confirmed }))
}
