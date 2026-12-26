//! 宿主界面 API：语言查询/设置与宿主 Webview 开发者工具。

use std::sync::Arc;

use cogx_core::contract::LanguageResult;
use cogx_core::contract::OkResult;
use cogx_core::contract::UiDevtoolsOpenParams;
use cogx_core::contract::UiLanguageSetParams;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;
use crate::window::WindowRequest;

/// 查询当前界面语言；启动初始化已保证语言非空，缺失时回退默认语言。
pub(super) async fn handle_ui_language_get(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let language = state
        .core
        .call(|core| core.current_language())
        .await?
        .unwrap_or_default();
    result_value(LanguageResult { language })
}

/// 保存界面语言并广播给宿主窗口与运行中插件。
pub(super) async fn handle_ui_language_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: UiLanguageSetParams = parse_params(params, "ui.language.set")?;
    let language = parsed.language;
    state
        .core
        .call(move |core| core.set_language(language))
        .await??;
    if let Some(app) = &state.app_handle {
        crate::tray::refresh_menu(app);
        crate::window::apply_language(app);
    }
    result_value(LanguageResult { language })
}

/// 打开指定窗口或当前窗口的 Webview 开发人员工具。
pub(super) async fn handle_ui_devtools_open(
    state: &Arc<ServerState>,
    identity: &cogx_core::identity::TokenIdentity,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: UiDevtoolsOpenParams = parse_params(params, "ui.devtools.open")?;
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
        "ui.devtools",
        "OPENED",
        Some(detail.as_str()),
    );
    result_value(OkResult { ok: true })
}
