//! 宿主主题与 UI 管理 API：列表、选择、说明书、克隆、删除与 UI 热切换。
//!
//! Rust 只提供字段、校验、持久化与分发；兼容性过滤、置灰与展示组合由前端完成。

use std::sync::Arc;

use cogx_core::contract::DEFAULT_UI_ID;
use cogx_core::contract::ThemeCloneParams;
use cogx_core::contract::ThemeDeleteParams;
use cogx_core::contract::ThemeReadmeParams;
use cogx_core::contract::ThemeSetParams;
use cogx_core::contract::UiReadmeParams;
use cogx_core::contract::UiSetParams;
use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// `theme.list` 入参：控制中心不带 workspace_id，工作区菜单携带当前工作区。
#[derive(Debug, Default, Deserialize)]
struct ThemeListParams {
    #[serde(default)]
    workspace_id: Option<WorkspaceId>,
}

/// `theme.list`：返回当前作用域可见的主题条目。
pub(super) fn handle_theme_list(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: ThemeListParams = parse_params(params, "theme.list")?;
    let themes = state.core.list_themes(parsed.workspace_id.as_ref())?;
    Ok(json!({ "themes": themes }))
}

/// `theme.set`：设置控制中心或工作区主题；空字符串表示清空。
pub(super) fn handle_theme_set(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: ThemeSetParams = parse_params(params, "theme.set")?;
    state
        .core
        .select_theme(parsed.workspace_id.as_ref(), &parsed.theme)?;
    Ok(json!({ "ok": true }))
}

/// `theme.readme`：读取主题说明书（Markdown 或已清洗 HTML）。
pub(super) fn handle_theme_readme(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ThemeReadmeParams = parse_params(params, "theme.readme")?;
    let readme = state
        .core
        .theme_readme(parsed.workspace_id.as_ref(), &parsed.theme_id)?;
    Ok(json!({ "readme": readme }))
}

/// `theme.clone`：把主题克隆到工作区私有目录并返回新主题视图。
pub(super) fn handle_theme_clone(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: ThemeCloneParams = parse_params(params, "theme.clone")?;
    let theme = state
        .core
        .clone_theme(&parsed.workspace_id, &parsed.theme_id)?;
    Ok(json!({ "theme": theme }))
}

/// `theme.delete`：删除全局或工作区私有主题，删除前自动备份并清空引用。
pub(super) fn handle_theme_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ThemeDeleteParams = parse_params(params, "theme.delete")?;
    state
        .core
        .delete_theme(parsed.workspace_id.as_ref(), &parsed.theme_id)?;
    Ok(json!({ "ok": true }))
}

/// `ui.list`：列出内置与全局 UI 及当前启用项。
pub(super) fn handle_ui_list(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let uis = state.core.list_uis();
    Ok(json!({ "uis": uis }))
}

/// `ui.set`：切换 UI；成功后切换 host_root 并重载所有窗口，失败时弹系统提示并回落内置 UI。
pub(super) fn handle_ui_set(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: UiSetParams = parse_params(params, "ui.set")?;
    match state.core.select_ui(&parsed.ui_id) {
        Ok(()) => {
            apply_ui_host_root(state, &parsed.ui_id);
            reload_all_windows(state);
            Ok(json!({ "ok": true }))
        }
        Err(error) => {
            // select_ui 已把 settings.json 重置为内置默认 UI 并清空所有主题。
            apply_ui_host_root(state, DEFAULT_UI_ID);
            if let Some(app) = &state.app_handle {
                crate::platform::prompt::show_native_alert(
                    app,
                    "CogX",
                    &format!("UI 加载失败，已恢复为内置默认界面：{error}"),
                    "error",
                );
            }
            reload_all_windows(state);
            Err(error)
        }
    }
}

/// `ui.readme`：读取 UI 的 `#cogx-readme` 内容。
pub(super) fn handle_ui_readme(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: UiReadmeParams = parse_params(params, "ui.readme")?;
    let readme = state.core.ui_readme(&parsed.ui_id)?;
    Ok(json!({ "readme": readme }))
}

// 按 UI 标识更新运行时 host_root；找不到时回落内置默认 UI 目录。
fn apply_ui_host_root(state: &Arc<ServerState>, ui_id: &str) {
    let ui = state
        .core
        .resolve_ui(ui_id)
        .or_else(|| state.core.resolve_ui(DEFAULT_UI_ID));
    if let Some(ui) = ui {
        state.set_host_root(ui.directory);
    }
}

// 让所有已存在窗口重新加载，按内存令牌表恢复各自页面；新窗口自然使用新 host_root。
fn reload_all_windows(state: &Arc<ServerState>) {
    let Some(app) = &state.app_handle else {
        return;
    };
    use tauri::Manager;
    for (_, window) in app.webview_windows() {
        let _ = window.eval("window.location.reload()");
    }
}
