// 宿主窗口 API：打开指定宿主 Webview 的开发人员工具。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;
use tauri_plugin_dialog::DialogExt;

use super::parse_params;
use crate::state::ServerState;
use crate::window::WindowRequest;

/// `internal.open_devtools` 入参。
#[derive(Debug, Deserialize)]
struct OpenDevtoolsParams {
    #[serde(default)]
    window_label: Option<String>,
}

/// `dialog.pick_directory` 入参。
#[derive(Debug, Default, Deserialize)]
struct PickDirectoryParams {
    #[serde(default)]
    title: Option<String>,
}

/// `dialog.native_alert` 入参。
#[derive(Debug, Deserialize)]
struct NativeAlertParams {
    #[serde(default)]
    title: Option<String>,
    message: String,
    #[serde(default)]
    level: Option<String>,
}

/// 弹出系统原生消息框；供宿主页面与启动/崩溃提示共用。
pub(super) async fn handle_dialog_native_alert(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: NativeAlertParams = parse_params(params, "dialog.native_alert")?;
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
        crate::native_prompt::show_native_alert(&app, &title, &message, &level);
    })
    .await
    .map_err(|error| CogxError::internal(format!("native alert task failed: {error}")))?;
    Ok(json!({ "ok": true }))
}

/// 调用系统原生文件夹选择器，返回用户选中的目录绝对路径；取消返回 null。
pub(super) async fn handle_dialog_pick_directory(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PickDirectoryParams = parse_params(params, "dialog.pick_directory")?;
    let Some(app) = state.app_handle.clone() else {
        return Err(CogxError::new(
            ErrorCode::NotSupported,
            "directory picker is unavailable without a window layer",
        )
        .into());
    };
    let (sender, receiver) = tokio::sync::oneshot::channel();
    let mut builder = app.dialog().file();
    if let Some(title) = parsed.title {
        let trimmed = title.trim();
        if !trimmed.is_empty() {
            builder = builder.set_title(trimmed);
        }
    }
    builder.pick_folder(move |folder| {
        let selected = folder
            .and_then(|item| item.into_path().ok())
            .map(|path| path.to_string_lossy().to_string());
        let _ = sender.send(selected);
    });
    let selected = receiver
        .await
        .map_err(|_| CogxError::internal("directory picker did not return a selection"))?;
    Ok(json!({ "path": selected }))
}

/// 打开指定窗口标签对应的 Webview 开发人员工具。
pub(super) fn handle_internal_open_devtools(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: OpenDevtoolsParams = parse_params(params, "internal.open_devtools")?;
    let label = match parsed.window_label {
        Some(value) if !value.trim().is_empty() => value.trim().to_string(),
        _ => {
            return Err(CogxError::invalid_argument("window_label is required").into());
        }
    };
    state.request_window(WindowRequest::OpenDevTools {
        window_label: label,
    });
    Ok(json!({ "ok": true }))
}
