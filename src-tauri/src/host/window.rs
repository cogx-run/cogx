// 宿主窗口 API：打开指定宿主 Webview 的开发人员工具。

use std::sync::Arc;

use cogx_core::CogxError;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;
use crate::window::WindowRequest;

/// `internal.open_devtools` 入参。
#[derive(Debug, Deserialize)]
struct OpenDevtoolsParams {
    #[serde(default)]
    window_label: Option<String>,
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
