//! 宿主对话框与弹窗回调 API：目录选择、原生提示、通知/确认/故障/授权提示窗回调。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::DialogConfirmRespondParams;
use cogx_core::contract::DialogFaultResolveParams;
use cogx_core::contract::DialogNativeAlertParams;
use cogx_core::contract::DialogPermissionOpenCenterParams;
use cogx_core::contract::DialogPickDirectoryParams;
use cogx_core::contract::DialogPickDirectoryResult;
use cogx_core::contract::DialogPickFilesParams;
use cogx_core::contract::DialogPickFilesResult;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::NotifyAckAction;
use cogx_core::contract::NotifyAckParams;
use cogx_core::contract::OkResult;
use cogx_core::contract::ResolvedResult;
use cogx_core::identity::TokenIdentity;
use cogx_core::identity::WindowKind;
use cogx_core::plugin_domain;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;
use crate::window::WindowRequest;

/// 弹出系统原生消息框；供宿主页面与启动/崩溃提示共用。
pub(super) async fn handle_dialog_native_alert(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: DialogNativeAlertParams = parse_params(params, "dialog.native_alert")?;
    let Some(app) = state.app_handle.clone() else {
        return Err(CogxError::new(
            ErrorCode::NotSupported,
            "native alert is unavailable without a window layer",
        )
        .into());
    };
    let title = parsed
        .title
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "CogX".to_string());
    let message = parsed.message.trim().to_string();
    if message.is_empty() {
        return Err(CogxError::invalid_argument("message is required").into());
    }
    let level = parsed.level.unwrap_or_else(|| "info".to_string());
    tokio::task::spawn_blocking(move || {
        crate::platform::prompt::show_native_alert(&app, &title, &message, &level);
    })
    .await
    .map_err(|error| CogxError::internal(format!("native alert task failed: {error}")))?;
    result_value(OkResult { ok: true })
}

/// 调用系统原生文件夹选择器，返回用户选中的目录绝对路径；取消返回 null。
pub(super) async fn handle_dialog_pick_directory(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: DialogPickDirectoryParams = parse_params(params, "dialog.pick_directory")?;
    let Some(app) = state.app_handle.clone() else {
        return Err(CogxError::new(
            ErrorCode::NotSupported,
            "directory picker is unavailable without a window layer",
        )
        .into());
    };
    let selected = crate::platform::picker::pick_directory(&app, parsed.title.as_deref()).await?;
    result_value(DialogPickDirectoryResult { path: selected })
}

/// `dialog.pick_files`：打开系统原生文件选择器，返回选中文件的绝对路径列表。
pub(super) async fn handle_dialog_pick_files(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: DialogPickFilesParams = parse_params(params, "dialog.pick_files")?;
    let Some(app) = state.app_handle.clone() else {
        return Err(CogxError::new(
            ErrorCode::NotSupported,
            "file picker is unavailable without a window layer",
        )
        .into());
    };
    let paths = crate::platform::picker::pick_files(
        &app,
        parsed.title.as_deref(),
        parsed.extensions.as_deref(),
    )
    .await?;
    result_value(DialogPickFilesResult { paths })
}

/// 合并通知回调：按 action 分发点击或关闭。
pub(super) async fn handle_dialog_notify_ack(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: NotifyAckParams = parse_params(params, "dialog.notify_ack")?;
    match parsed.action {
        NotifyAckAction::Click => ack_notify_click(state, &parsed.notification_id).await?,
        NotifyAckAction::Dismiss => ack_notify_dismiss(state, &parsed.notification_id).await?,
    }
    result_value(OkResult { ok: true })
}

// 用户点击通知卡：关闭窗口；插件仍在运行时聚焦插件并推送 `notify-click`，否则不做任何事。
async fn ack_notify_click(state: &ServerState, notification_id: &str) -> anyhow::Result<()> {
    let notification_id = notification_id.to_string();
    state
        .core
        .call(move |core| -> anyhow::Result<()> {
            core.request_window(WindowRequest::CloseNotification {
                notification_id: notification_id.clone(),
            });
            let Some(record) = core.take_notification(&notification_id) else {
                return Ok(());
            };
            let source = record.plugin_id.source()?;
            let plugin_name = record.plugin_id.plugin_name()?;
            let domain = plugin_domain(&plugin_name, &source, &record.workspace_id);
            if !core.has_plugin_instance(&record.workspace_id, &record.plugin_id) {
                return Ok(());
            }
            core.push_plugin_event_to_instance(
                &record.workspace_id,
                &record.plugin_id,
                "notify-click",
                record.data,
            );
            core.request_window(WindowRequest::FocusPlugin {
                workspace_id: record.workspace_id,
                plugin_id: record.plugin_id,
                domain,
            });
            Ok(())
        })
        .await?
}

// 通知卡自动消失：移除记录并关闭窗口。
async fn ack_notify_dismiss(state: &ServerState, notification_id: &str) -> anyhow::Result<()> {
    let notification_id = notification_id.to_string();
    state
        .core
        .call(move |core| {
            core.forget_notification(&notification_id);
            core.request_window(WindowRequest::CloseNotification { notification_id });
        })
        .await?;
    Ok(())
}

/// 确认窗口回传用户选择：解析挂起请求并关闭窗口。
pub(super) async fn handle_dialog_confirm_respond(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: DialogConfirmRespondParams = parse_params(params, "dialog.confirm_respond")?;
    let request_id = parsed.request_id;
    let confirmed = parsed.confirmed;
    let resolved = state
        .core
        .call(move |core| {
            let resolved = core.resolve_pending_confirm(&request_id, confirmed);
            if resolved {
                core.request_window(WindowRequest::CloseConfirm {
                    request_id: request_id.clone(),
                });
            }
            resolved
        })
        .await?;
    result_value(ResolvedResult { resolved })
}

/// 故障弹窗回传用户选择：仅处理仍挂起的故障编号。
pub(super) async fn handle_dialog_fault_resolve(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: DialogFaultResolveParams = parse_params(params, "dialog.fault_resolve")?;
    let fault_id = parsed.fault_id;
    let action = parsed.action;
    let resolved = state
        .core
        .call(move |core| core.resolve_plugin_fault(&fault_id, action))
        .await??;
    result_value(ResolvedResult { resolved })
}

/// 从授权提示窗定位控制中心对应插件的授权面板，并关闭当前提示窗。
pub(super) async fn handle_dialog_permission_open_center(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: DialogPermissionOpenCenterParams =
        parse_params(params, "dialog.permission_open_center")?;
    let workspace_id = parsed.workspace_id;
    let plugin_id = parsed.plugin_id;
    let panel_data = json!({
        "workspace_id": workspace_id.as_str(),
        "plugin_id": plugin_id.as_str(),
        "panel": "permissions",
    });
    {
        let mut guard = cogx_core::lock_recover(&state.control_theme_context);
        guard.update("workspace".to_string(), Some(workspace_id.clone()));
    }
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        Some(&plugin_id),
        "control.locate",
        "OK",
        Some(
            format!(
                "workspace={} plugin={} panel=permissions",
                workspace_id.as_str(),
                plugin_id.as_str()
            )
            .as_str(),
        ),
    );
    let theme_workspace = workspace_id.clone();
    let port = state.port;
    let auth_label = if identity.window_kind() == WindowKind::DialogAuth {
        identity.window_label().map(str::to_string)
    } else {
        None
    };
    state
        .core
        .call(move |core| {
            core.emit_settings_open(panel_data);
            crate::server::theme::push_theme_links(
                core,
                port,
                Some(&theme_workspace),
                Some(cogx_core::CONTROL_WINDOW_LABEL),
            );
            core.request_window(WindowRequest::OpenControl);
            if let Some(label) = auth_label {
                core.request_window(WindowRequest::CloseAuthDialog {
                    window_label: label,
                });
            }
        })
        .await?;
    result_value(OkResult { ok: true })
}

/// 关闭当前授权提示窗；只有授权提示窗自身调用时才关闭窗口。
pub(super) async fn handle_dialog_auth_dismiss(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    _params: Value,
) -> anyhow::Result<Value> {
    if identity.window_kind() == WindowKind::DialogAuth
        && let Some(label) = identity.window_label().map(str::to_string)
    {
        state
            .core
            .call(move |core| {
                core.request_window(WindowRequest::CloseAuthDialog {
                    window_label: label,
                });
            })
            .await?;
    }
    result_value(OkResult { ok: true })
}
