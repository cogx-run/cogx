//! 宿主主题与 UI 管理 API：列表、详情、选择、克隆、删除、时间表与 UI 热切换。
//!
//! Rust 只提供字段、校验、持久化与分发；兼容性过滤、置灰与展示组合由前端完成。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::DEFAULT_UI_ID;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::OkResult;
use cogx_core::contract::SortOrder;
use cogx_core::contract::ThemeCloneParams;
use cogx_core::contract::ThemeContextUpdateParams;
use cogx_core::contract::ThemeDeleteParams;
use cogx_core::contract::ThemeDetailParams;
use cogx_core::contract::ThemeListParams;
use cogx_core::contract::ThemeListResult;
use cogx_core::contract::ThemeResult;
use cogx_core::contract::ThemeScheduleResult;
use cogx_core::contract::ThemeScheduleSaveParams;
use cogx_core::contract::ThemeSelectParams;
use cogx_core::contract::UiDetailParams;
use cogx_core::contract::UiListParams;
use cogx_core::contract::UiListResult;
use cogx_core::contract::UiSelectParams;
use cogx_core::contract::contains_search;
use cogx_core::contract::normalize_search;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
use cogx_core::identity::TokenIdentity;
use cogx_core::identity::WindowKind;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// `theme.list`：返回当前作用域可见的主题资源，支持搜索、排序与分页。
pub(super) async fn handle_theme_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ThemeListParams = parse_params(params, "theme.list")?;
    let (mut themes, base_preview) = state
        .core
        .call(move |core| {
            let base_preview = core.base_theme_preview();
            let themes = core.list_themes(parsed.workspace_id.as_ref())?;
            Ok::<_, anyhow::Error>((themes, base_preview))
        })
        .await??;
    if let Some(needle) = normalize_search(parsed.search.as_deref()) {
        themes.retain(|theme| {
            let mut haystack = format!(
                "{} {} {} {}",
                theme.theme_id, theme.title, theme.author, theme.description
            );
            for keyword in &theme.keywords {
                haystack.push(' ');
                haystack.push_str(keyword);
            }
            contains_search(&haystack, &needle)
        });
    }
    let order = parsed.order.unwrap_or(SortOrder::Asc);
    let sort_key = parsed.sort.as_deref().unwrap_or("default");
    match sort_key {
        "default" | "id" => themes.sort_by(|left, right| left.theme_id.cmp(&right.theme_id)),
        "title" | "name" => themes.sort_by(|left, right| {
            left.title
                .to_lowercase()
                .cmp(&right.title.to_lowercase())
                .then_with(|| left.theme_id.cmp(&right.theme_id))
        }),
        other => {
            return Err(
                CogxError::invalid_argument(format!("unsupported theme sort: {other}")).into(),
            );
        }
    }
    if order == SortOrder::Desc {
        themes.reverse();
    }
    let window = resolve_page(parsed.page, parsed.page_size);
    let (page_themes, total, has_more) = paginate(themes, window);
    result_value(ThemeListResult {
        themes: page_themes,
        base_preview,
        page: window.page,
        page_size: window.page_size,
        total,
        has_more,
    })
}

/// `theme.detail`：读取主题资源与说明书原文。
pub(super) async fn handle_theme_detail(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ThemeDetailParams = parse_params(params, "theme.detail")?;
    let detail = state
        .core
        .call(move |core| core.theme_detail(parsed.workspace_id.as_ref(), &parsed.theme_id))
        .await??;
    result_value(detail)
}

/// `theme.select`：设置控制中心或工作区主题；空字符串表示清空。
pub(super) async fn handle_theme_select(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ThemeSelectParams = parse_params(params, "theme.select")?;
    state
        .core
        .call(move |core| core.select_theme(parsed.workspace_id.as_ref(), &parsed.theme))
        .await??;
    result_value(OkResult { ok: true })
}

/// `theme.context.update`：控制中心上报当前全域切换器所在域与工作区；上下文变化时由 Rust 主动推送主题链接。
pub(super) async fn handle_theme_context_update(
    state: &Arc<ServerState>,
    identity: &TokenIdentity,
    params: Value,
) -> anyhow::Result<Value> {
    if identity.window_kind() != WindowKind::Control {
        return Err(CogxError::new(
            ErrorCode::PermissionDenied,
            "theme.context.update is only available for the control center window",
        )
        .into());
    }
    let parsed: ThemeContextUpdateParams = parse_params(params, "theme.context.update")?;
    if !matches!(parsed.domain.as_str(), "global" | "workshop" | "workspace") {
        return Err(CogxError::invalid_argument(format!(
            "unsupported control domain: {}",
            parsed.domain
        ))
        .into());
    }
    let domain = parsed.domain;
    let workspace_id = parsed.workspace_id;
    let effective = if domain == "workspace" {
        workspace_id.clone()
    } else {
        None
    };
    let changed = {
        let mut guard = cogx_core::lock_recover(&state.control_theme_context);
        guard.update(domain.clone(), workspace_id)
    };
    if changed {
        let detail = format!(
            "domain={} workspace={}",
            domain,
            effective.as_ref().map(|id| id.as_str()).unwrap_or("")
        );
        state.logger().log_system(
            "info",
            effective.as_ref(),
            None,
            "theme.context.update",
            "OK",
            Some(detail.as_str()),
        );
    }
    // 即使上下文未变也补推一次：控制中心重开或重连后可能刚加载过初始 HTML，需要按当前上下文刷新主题。
    let port = state.port;
    state
        .core
        .call(move |core| {
            crate::server::theme::push_theme_links(
                core,
                port,
                effective.as_ref(),
                Some(cogx_core::CONTROL_WINDOW_LABEL),
            );
        })
        .await?;
    result_value(OkResult { ok: true })
}

/// `theme.schedule.save`：设置控制中心或工作区的主题时间表；保存后立即按当前时间套用一次。
pub(super) async fn handle_theme_schedule_save(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ThemeScheduleSaveParams = parse_params(params, "theme.schedule.save")?;
    let schedule = state
        .core
        .call(move |core| core.set_theme_schedule(parsed.workspace_id.as_ref(), parsed.schedule))
        .await??;
    result_value(ThemeScheduleResult { schedule })
}

/// `theme.clone`：把主题克隆到工作区私有目录并返回新主题资源。
pub(super) async fn handle_theme_clone(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ThemeCloneParams = parse_params(params, "theme.clone")?;
    let theme = state
        .core
        .call(move |core| core.clone_theme(&parsed.workspace_id, &parsed.theme_id))
        .await??;
    result_value(ThemeResult { theme })
}

/// `theme.delete`：删除全局或工作区私有主题，删除前自动备份并清空引用。
pub(super) async fn handle_theme_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ThemeDeleteParams = parse_params(params, "theme.delete")?;
    state
        .core
        .call(move |core| core.delete_theme(parsed.workspace_id.as_ref(), &parsed.theme_id))
        .await??;
    result_value(OkResult { ok: true })
}

/// `ui.list`：列出内置与全局 UI 资源，支持搜索、排序与分页。
pub(super) async fn handle_ui_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: UiListParams = parse_params(params, "ui.list")?;
    let mut uis = state.core.call(|core| core.list_uis()).await?;
    if let Some(needle) = normalize_search(parsed.search.as_deref()) {
        uis.retain(|ui| {
            let mut haystack =
                format!("{} {} {} {}", ui.ui_id, ui.title, ui.author, ui.description);
            for keyword in &ui.keywords {
                haystack.push(' ');
                haystack.push_str(keyword);
            }
            contains_search(&haystack, &needle)
        });
    }
    let order = parsed.order.unwrap_or(SortOrder::Asc);
    let sort_key = parsed.sort.as_deref().unwrap_or("default");
    match sort_key {
        "default" | "id" => uis.sort_by(|left, right| left.ui_id.cmp(&right.ui_id)),
        "title" | "name" => uis.sort_by(|left, right| {
            left.title
                .to_lowercase()
                .cmp(&right.title.to_lowercase())
                .then_with(|| left.ui_id.cmp(&right.ui_id))
        }),
        other => {
            return Err(cogx_core::CogxError::invalid_argument(format!(
                "unsupported ui sort: {other}"
            ))
            .into());
        }
    }
    if order == SortOrder::Desc {
        uis.reverse();
    }
    let window = resolve_page(parsed.page, parsed.page_size);
    let (page_uis, total, has_more) = paginate(uis, window);
    result_value(UiListResult {
        uis: page_uis,
        page: window.page,
        page_size: window.page_size,
        total,
        has_more,
    })
}

/// `ui.detail`：读取 UI 资源与说明书原文。
pub(super) async fn handle_ui_detail(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: UiDetailParams = parse_params(params, "ui.detail")?;
    let detail = state
        .core
        .call(move |core| core.ui_detail(&parsed.ui_id))
        .await??;
    result_value(detail)
}

/// `ui.select`：切换 UI；成功后切换 host_root 并重载所有窗口，失败时弹系统提示并回落内置 UI。
pub(super) async fn handle_ui_select(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: UiSelectParams = parse_params(params, "ui.select")?;
    let ui_id = parsed.ui_id;
    let select_id = ui_id.clone();
    match state
        .core
        .call(move |core| core.select_ui(&select_id))
        .await
    {
        Ok(Ok(())) => {
            apply_ui_host_root(state, &ui_id).await;
            reload_all_windows(state);
            result_value(OkResult { ok: true })
        }
        Ok(Err(error)) => {
            // select_ui 已把 settings.json 重置为内置默认 UI 并清空所有主题。
            apply_ui_host_root(state, DEFAULT_UI_ID).await;
            if let Some(app) = &state.app_handle {
                let detail = error.to_string();
                let message = crate::i18n::text_with(
                    crate::window::current_language(app),
                    "startup.uiFallback",
                    &[("detail", detail.as_str())],
                );
                crate::platform::prompt::show_native_alert(app, "CogX", message.as_str(), "error");
            }
            reload_all_windows(state);
            Err(error)
        }
        Err(error) => Err(error),
    }
}

// 按 UI 标识更新运行时 host_root；找不到时回落内置默认 UI 目录。
async fn apply_ui_host_root(state: &Arc<ServerState>, ui_id: &str) {
    let ui_id = ui_id.to_string();
    let ui = state
        .core
        .call(move |core| {
            core.resolve_ui(&ui_id)
                .or_else(|| core.resolve_ui(DEFAULT_UI_ID))
        })
        .await
        .ok()
        .flatten();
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
    for (label, window) in app.webview_windows() {
        if let Err(error) = window.eval("window.location.reload()") {
            state.logger().log_system(
                "warn",
                None,
                None,
                "ui.reload",
                "FAILED",
                Some(format!("window={label} error={error}").as_str()),
            );
        }
    }
}
