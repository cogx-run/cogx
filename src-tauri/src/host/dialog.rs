//! 宿主对话框与弹窗回调 API：目录选择、原生提示与统一弹窗回执入口。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::DialogNativeAlertParams;
use cogx_core::contract::DialogPickDirectoryParams;
use cogx_core::contract::DialogPickDirectoryResult;
use cogx_core::contract::DialogPickFilesParams;
use cogx_core::contract::DialogPickFilesResult;
use cogx_core::contract::DialogResolveParams;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::NotifyAckAction;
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

/// 统一处理通知、确认、故障、授权弹窗回执。
pub(super) async fn handle_dialog_resolve(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: DialogResolveParams = parse_params(params, "dialog.resolve")?;
    match parsed {
        DialogResolveParams::Notify {
            notification_id,
            action,
        } => {
            match action {
                NotifyAckAction::Click => ack_notify_click(state, &notification_id).await?,
                NotifyAckAction::Dismiss => ack_notify_dismiss(state, &notification_id).await?,
            }
            result_value(ResolvedResult { resolved: true })
        }
        DialogResolveParams::Confirm {
            request_id,
            confirmed,
        } => {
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
        DialogResolveParams::Fault { fault_id, action } => {
            let resolved = state
                .core
                .call(move |core| core.resolve_plugin_fault(&fault_id, action))
                .await??;
            result_value(ResolvedResult { resolved })
        }
        DialogResolveParams::AuthDismiss => {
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
            result_value(ResolvedResult { resolved: true })
        }
        DialogResolveParams::AuthOpenCenter {
            workspace_id,
            plugin_id,
        } => {
            open_permission_center(state, identity, workspace_id, plugin_id).await?;
            result_value(ResolvedResult { resolved: true })
        }
    }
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

// 从授权提示窗定位控制中心对应插件的授权面板，并关闭当前提示窗。
async fn open_permission_center(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    workspace_id: cogx_core::contract::WorkspaceId,
    plugin_id: cogx_core::contract::PluginId,
) -> anyhow::Result<()> {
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
    Ok(())
}
