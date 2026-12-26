//! 通知卡窗、确认浮窗、故障弹窗与授权提示窗：统一弹窗外观、令牌登记与销毁清理。

use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindowBuilder;

mod auth;
mod confirm;
mod fault;
mod notify;

pub(super) use auth::close_auth_window;
pub(super) use auth::ensure_auth_window;
pub(super) use confirm::ensure_confirm_window;
pub(super) use fault::ensure_fault_window;
pub(super) use notify::ensure_notification_window;

use super::WindowContext;

/// 自绘标题栏高度（逻辑像素），窗口高度在内容区基础上追加该值。
const DIALOG_TITLEBAR_HEIGHT: f64 = 36.0;

/// 弹窗窗口构建参数：尺寸、定位与焦点行为；其余外观统一由平台弹窗 chrome 决定。
struct DialogWindowOptions {
    label: String,
    title: String,
    url: tauri::Url,
    width: f64,
    height: f64,
    center: bool,
    position: Option<(f64, f64)>,
    focused: bool,
    skip_taskbar: bool,
}

// 组装带查询参数的宿主页面地址；参数统一交给 URL 库编码。
fn build_page_url(
    host: &str,
    port: u16,
    path: &str,
    pairs: &[(&str, &str)],
) -> anyhow::Result<tauri::Url> {
    let mut url = format!("http://{host}:{port}{path}")
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid host page url: {error}"))?;
    {
        let mut query = url.query_pairs_mut();
        for (key, value) in pairs {
            query.append_pair(key, value);
        }
    }
    Ok(url)
}

// 为弹窗登记宿主窗口令牌。
fn ensure_dialog_token(
    app: &AppHandle,
    label: &str,
    kind: WindowKind,
    workspace_id: Option<WorkspaceId>,
    subject: Option<String>,
) -> anyhow::Result<()> {
    if let Some(context) = app.try_state::<WindowContext>() {
        let label = label.to_string();
        context.server.core.call_blocking(move |core| {
            core.ensure_host_window_token(&label, kind, workspace_id, subject)
        })??;
    }
    Ok(())
}

// 弹窗创建失败时回收刚签发的令牌。
fn revoke_dialog_token(app: &AppHandle, label: &str) {
    if let Some(context) = app.try_state::<WindowContext>() {
        let label = label.to_string();
        if let Err(error) = context
            .server
            .core
            .call_blocking(move |core| core.revoke_host_window(&label))
        {
            crate::state::log_core_call_failure(&context.server, "dialog.window.cleanup", &error);
        }
    }
}

// 聚焦已存在的弹窗；命中返回 true。
fn focus_existing_dialog(app: &AppHandle, label: &str) -> bool {
    if let Some(window) = app.get_webview_window(label) {
        crate::window::focus_window(&window);
        return true;
    }
    false
}

// 按统一弹窗外观创建窗口：无边框、置顶、禁用浏览器快捷键与拖放；创建失败时回收已签发令牌。
fn build_dialog_window(
    app: &AppHandle,
    options: DialogWindowOptions,
) -> anyhow::Result<tauri::WebviewWindow> {
    let chrome = crate::platform::window::dialog_window_chrome();
    let mut builder = WebviewWindowBuilder::new(
        app,
        options.label.as_str(),
        WebviewUrl::External(options.url),
    )
    .title(options.title)
    .inner_size(options.width, options.height)
    .resizable(false)
    .decorations(chrome.decorations)
    .transparent(chrome.transparent)
    .background_color(chrome.background)
    .browser_accelerator_keys(false)
    .zoom_hotkeys_enabled(false)
    .disable_drag_drop_handler()
    .always_on_top(true)
    .focused(options.focused)
    .skip_taskbar(options.skip_taskbar);
    if options.center {
        builder = builder.center();
    }
    if let Some((x, y)) = options.position {
        builder = builder.position(x, y);
    }
    if let Some(shadow) = chrome.shadow {
        builder = builder.shadow(shadow);
    }
    let window = match builder.build() {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免遗留无主窗口令牌。
            revoke_dialog_token(app, &options.label);
            return Err(error.into());
        }
    };
    crate::platform::window::apply_host_window_corners(&window);
    Ok(window)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::build_page_url;
    use cogx_core::identity::HOST_DOMAIN;

    // 覆盖：故障弹窗 URL 只携带故障类型、插件标识与原始诊断信息，不携带 Rust 生成的文案。
    #[test]
    fn builds_fault_dialog_url_with_raw_fault_fields() -> anyhow::Result<()> {
        let url = build_page_url(
            HOST_DOMAIN,
            51234,
            "/dialog.html",
            &[
                ("type", "fault"),
                ("fault_id", "n-3"),
                ("kind", "ready_timeout"),
                ("plugin_id", "local.pet"),
                ("message", "ready handshake timed out"),
                ("source", "Demo · local.pet"),
            ],
        )?;
        let pairs: Vec<(String, String)> = url
            .query_pairs()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        assert!(pairs.contains(&("type".to_string(), "fault".to_string())));
        assert!(pairs.contains(&("kind".to_string(), "ready_timeout".to_string())));
        assert!(pairs.contains(&("plugin_id".to_string(), "local.pet".to_string())));
        assert!(pairs.contains(&(
            "message".to_string(),
            "ready handshake timed out".to_string()
        )));
        assert!(!pairs.iter().any(|(key, _)| key == "title"));
        Ok(())
    }

    // 覆盖：通知与确认落在 cogx.localhost，共用 dialog.html 并以 type 区分且参数正确编码。
    #[test]
    fn builds_dialog_urls_with_type_query() -> anyhow::Result<()> {
        let notify = build_page_url(
            HOST_DOMAIN,
            51234,
            "/dialog.html",
            &[("type", "notify"), ("id", "n-1"), ("title", "a b")],
        )?;
        assert_eq!(notify.host_str(), Some("cogx.localhost"));
        let pairs: Vec<(String, String)> = notify
            .query_pairs()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        assert!(pairs.contains(&("type".to_string(), "notify".to_string())));
        assert!(pairs.contains(&("title".to_string(), "a b".to_string())));
        let confirm = build_page_url(
            HOST_DOMAIN,
            51234,
            "/dialog.html",
            &[("type", "confirm"), ("request_id", "n-2")],
        )?;
        assert!(confirm.as_str().contains("type=confirm"));
        Ok(())
    }
}
