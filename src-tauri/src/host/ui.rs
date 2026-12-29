//! 宿主窗口开发者工具 API：打开指定窗口或当前窗口的 Webview 开发者工具。

use std::sync::Arc;

use cogx_core::contract::OkResult;
use cogx_core::contract::WindowDevtoolsOpenParams;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;
use crate::window::WindowRequest;

/// 打开指定窗口或当前窗口的 Webview 开发人员工具。
pub(super) async fn handle_window_devtools_open(
    state: &Arc<ServerState>,
    identity: &cogx_core::identity::TokenIdentity,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WindowDevtoolsOpenParams = parse_params(params, "window.devtools.open")?;
    let label = match parsed
        .window_label
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => value.to_string(),
        None => identity
            .window_label()
            .map(str::to_string)
            .ok_or_else(|| cogx_core::CogxError::invalid_argument("window_label is required"))?,
    };
    let detail = format!("window_label={label}");
    state
        .core
        .call(move |core| {
            core.request_window(WindowRequest::OpenDevTools {
                window_label: label,
            })
        })
        .await?;
    state.logger().log_system(
        "info",
        None,
        None,
        "window.devtools",
        "OPENED",
        Some(detail.as_str()),
    );
    result_value(OkResult { ok: true })
}
