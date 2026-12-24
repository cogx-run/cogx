// 通知与确认 API 分派：参数校验、限流判定、窗口请求与挂起确认等待。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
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
pub(super) async fn handle_notify(
    state: &Arc<ServerState>,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: NotifyParams = serde_json::from_value(params)
        .map_err(|error| CogxError::invalid_argument(format!("invalid notify params: {error}")))?;
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let data = match parsed.data {
        Some(value) => value,
        None => Value::Null,
    };
    let title = parsed.title;
    let body = parsed.body;
    state
        .core
        .call(move |core| {
            let notification_id = core.next_notification_id();
            core.remember_notification(
                notification_id.clone(),
                NotificationRecord {
                    workspace_id: workspace_id.clone(),
                    plugin_id: plugin_id.clone(),
                    data,
                },
            );
            let source_label = format!(
                "{} · {}",
                core.workspace_display_name(&workspace_id),
                plugin_id.as_str()
            );
            core.request_window(WindowRequest::OpenNotification {
                notification_id,
                workspace_id,
                plugin_id,
                title,
                body,
                source_label,
                host_kind: None,
            });
        })
        .await?;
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
    // 无窗口层（测试或无界面环境）时无法弹窗，直接按取消返回。
    if !state.core.call(|core| core.has_window_layer()).await? {
        return Ok(json!({ "confirmed": false }));
    }
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let confirm_text = match parsed.confirm_text {
        Some(value) if !value.trim().is_empty() => value,
        _ => String::new(),
    };
    let cancel_text = match parsed.cancel_text {
        Some(value) if !value.trim().is_empty() => value,
        _ => String::new(),
    };
    let title = parsed.title;
    let message = parsed.message;
    let (sender, receiver) = oneshot::channel();
    state
        .core
        .call(move |core| {
            let request_id = core.next_notification_id();
            core.insert_pending_confirm(
                request_id.clone(),
                PendingConfirm {
                    workspace_id: workspace_id.clone(),
                    plugin_id: plugin_id.clone(),
                    sender,
                },
            );
            let source_label = format!(
                "{} · {}",
                core.workspace_display_name(&workspace_id),
                plugin_id.as_str()
            );
            core.request_window(WindowRequest::OpenConfirm {
                request_id,
                workspace_id,
                plugin_id,
                title,
                message,
                confirm_text,
                cancel_text,
                source_label,
                host_kind: None,
            });
        })
        .await?;
    let confirmed = receiver.await.unwrap_or_default();
    Ok(json!({ "confirmed": confirmed }))
}
