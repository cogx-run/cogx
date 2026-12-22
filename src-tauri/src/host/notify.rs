// 宿主通知与确认窗口回调 API：通知点击/自动消失与确认应答回传。

use std::sync::Arc;

use cogx_core::contract::NotifyAckAction;
use cogx_core::contract::NotifyAckParams;
use cogx_core::plugin_domain;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;
use crate::window::WindowRequest;

/// 确认窗口回传入参：请求编号与用户选择。
#[derive(Debug, Deserialize)]
struct ConfirmRespondParams {
    request_id: String,
    confirmed: bool,
}

/// 合并通知回调：按 action 分发点击或关闭。
pub(super) fn handle_notify_ack(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: NotifyAckParams = parse_params(params, "notify.ack")?;
    match parsed.action {
        NotifyAckAction::Click => ack_notify_click(state, &parsed.notification_id)?,
        NotifyAckAction::Dismiss => ack_notify_dismiss(state, &parsed.notification_id),
    }
    Ok(json!({ "ok": true }))
}

// 用户点击通知卡：关闭窗口；插件仍在运行时聚焦插件并推送 `notify-click`，否则不做任何事。
fn ack_notify_click(state: &ServerState, notification_id: &str) -> anyhow::Result<()> {
    state.request_window(WindowRequest::CloseNotification {
        notification_id: notification_id.to_string(),
    });
    let Some(record) = state.take_notification(notification_id) else {
        return Ok(());
    };
    let source = record.plugin_id.source()?;
    let plugin_name = record.plugin_id.plugin_name()?;
    let domain = plugin_domain(&plugin_name, &source, &record.workspace_id);
    if !state.has_plugin_instance(&record.workspace_id, &record.plugin_id) {
        return Ok(());
    }
    state.push_plugin_event_to_instance(
        &record.workspace_id,
        &record.plugin_id,
        "notify-click",
        record.data,
    );
    state.request_window(WindowRequest::FocusPlugin {
        workspace_id: record.workspace_id,
        plugin_id: record.plugin_id,
        domain,
    });
    Ok(())
}

// 通知卡自动消失：移除记录并关闭窗口。
fn ack_notify_dismiss(state: &ServerState, notification_id: &str) {
    state.forget_notification(notification_id);
    state.request_window(WindowRequest::CloseNotification {
        notification_id: notification_id.to_string(),
    });
}

/// 确认窗口回传用户选择：解析挂起请求并关闭窗口。
pub(super) fn handle_confirm_respond(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ConfirmRespondParams = parse_params(params, "confirm.respond")?;
    let resolved = state.resolve_pending_confirm(&parsed.request_id, parsed.confirmed);
    if resolved {
        state.request_window(WindowRequest::CloseConfirm {
            request_id: parsed.request_id,
        });
    }
    Ok(json!({ "resolved": resolved }))
}
