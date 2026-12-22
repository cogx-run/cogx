//! 宿主界面 API：语言查询/设置、原生文案下发与宿主 Webview 开发者工具。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::UiLabels;
use cogx_core::contract::UiLanguage;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;
use crate::window::WindowRequest;

/// `ui.set_language` 入参：目标具体语言。
#[derive(Debug, Deserialize)]
struct LanguageSetParams {
    language: UiLanguage,
}

/// `ui.open_devtools` 入参。
#[derive(Debug, Deserialize)]
struct OpenDevtoolsParams {
    #[serde(default)]
    window_label: Option<String>,
}

/// 查询当前界面语言；尚未设置时返回 null。
pub(super) fn handle_ui_get_language(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    Ok(json!({ "language": state.current_language() }))
}

/// 保存界面语言并广播给宿主窗口与运行中插件。
pub(super) fn handle_ui_set_language(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LanguageSetParams = parse_params(params, "ui.set_language")?;
    state.set_language(parsed.language)?;
    Ok(json!({ "language": parsed.language }))
}

/// 保存前端下发的原生界面文案，并立即刷新托盘菜单与 Rust 创建的窗口标题。
pub(super) fn handle_ui_set_labels(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let labels: UiLabels = parse_params(params, "ui.set_labels")?;
    state.set_ui_labels(labels);
    if let Some(app) = &state.app_handle {
        crate::tray::refresh_menu(app);
        crate::window::apply_ui_labels(app);
    }
    Ok(json!({ "ok": true }))
}

/// 打开指定窗口标签对应的 Webview 开发人员工具。
pub(super) fn handle_ui_open_devtools(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: OpenDevtoolsParams = parse_params(params, "ui.open_devtools")?;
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
