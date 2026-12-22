// 宿主通知与确认窗口回调 API：通知点击/自动消失与确认应答回传。

use std::sync::Arc;

use cogx_core::contract::EventName;
use cogx_core::contract::HOST_SENDER;
use cogx_core::contract::NotifyAckAction;
use cogx_core::contract::NotifyAckParams;
use cogx_core::contract::PushFrame;
use cogx_core::plugin_domain;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;
use crate::window::WindowRequest;

/// 通知窗口回传入参：通知编号。
#[derive(Debug, Deserialize)]
struct NotificationParams {
    notification_id: String,
}

/// 确认窗口回传入参：请求编号与用户选择。
#[derive(Debug, Deserialize)]
struct ConfirmRespondParams {
    request_id: String,
    confirmed: bool,
}

/// 合并通知回调：按 action 分发点击或关闭。
pub(super) fn handle_notify_ack(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: NotifyAckParams = parse_params(params, "notify.ack")?;
    let request = json!({ "notification_id": parsed.notification_id });
    match parsed.action {
        NotifyAckAction::Click => handle_notify_click(state, request),
        NotifyAckAction::Dismiss => handle_notify_dismiss(state, request),
    }
}

/// 用户点击通知卡：关闭窗口；插件仍在运行时聚焦插件并推送 `notify-click`，否则不做任何事。
pub(super) fn handle_notify_click(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: NotificationParams = parse_params(params, "notify.click")?;
    let notification_id = parsed.notification_id;
    let Some(record) = state.take_notification(&notification_id) else {
        state.request_window(WindowRequest::CloseNotification { notification_id });
        return Ok(json!({ "ok": true }));
    };
    state.request_window(WindowRequest::CloseNotification {
        notification_id: notification_id.clone(),
    });
    let source = record.plugin_id.source()?;
    let plugin_name = record.plugin_id.plugin_name()?;
    let domain = plugin_domain(&plugin_name, &source, &record.workspace_id);
    let instance = {
        let tokens = state
            .tokens()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        tokens.lookup_by_domain(&domain)
    };
    if let Some(instance) = instance {
        let event = EventName::parse("notify-click")?;
        let frame = PushFrame {
            event,
            sender: HOST_SENDER.to_string(),
            data: record.data,
            binary: false,
        };
        let encoded = frame.encode_frame(&[])?;
        for connection in instance.page_connections {
            state.send_frame(connection, encoded.clone());
        }
        state.request_window(WindowRequest::FocusPlugin {
            workspace_id: record.workspace_id,
            plugin_id: record.plugin_id,
            domain,
        });
    }
    Ok(json!({ "ok": true }))
}

/// 通知卡自动消失：移除记录并关闭窗口。
pub(super) fn handle_notify_dismiss(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: NotificationParams = parse_params(params, "notify.dismiss")?;
    state.forget_notification(&parsed.notification_id);
    state.request_window(WindowRequest::CloseNotification {
        notification_id: parsed.notification_id,
    });
    Ok(json!({ "ok": true }))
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
