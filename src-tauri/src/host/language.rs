// 宿主界面语言与原生文案 API：查询/设置语言、保存前端下发的托盘与窗口标题文案。

use std::sync::Arc;

use cogx_core::contract::UiLabels;
use cogx_core::contract::UiLanguage;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// `language.set` 入参：目标具体语言。
#[derive(Debug, Deserialize)]
struct LanguageSetParams {
    language: UiLanguage,
}

/// 查询当前界面语言；尚未设置时返回 null。
pub(super) fn handle_language_get(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    Ok(json!({ "language": state.current_language() }))
}

/// 保存界面语言并广播给宿主窗口与运行中插件。
pub(super) fn handle_language_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: LanguageSetParams = parse_params(params, "language.set")?;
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
