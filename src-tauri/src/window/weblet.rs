//! Weblet 远程窗口：远程页面加载、引擎级初始化脚本注入、独立站点数据与应用外跳转名单。

use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use cogx_core::contract::PluginConfig;
use cogx_core::contract::PluginTransportKind;
use cogx_core::contract::SoloWindowState;
use cogx_core::contract::UiLanguage;
use cogx_core::identity::Token;
use cogx_core::identity::TokenIdentity;
use cogx_core::runtime::state::PluginAsset;
use cogx_core::window_state::SoloSizeConstraints;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindow;
use tauri::WebviewWindowBuilder;

use super::WindowContext;
use super::solo::SoloOpenRequest;

// Weblet 窗口初始化数据：令牌、插件资源、配置与注入样式。
struct WebletWindowData {
    token: Token,
    identity: TokenIdentity,
    asset: PluginAsset,
    config: PluginConfig,
    navbar_enabled: bool,
    language: Option<UiLanguage>,
    developer_mode: bool,
    navbar_css: String,
    document_css: String,
}

/// 创建 Weblet 远程窗口：按 meta 决定系统标题栏与透明背景，注入初始化脚本并隔离站点数据。
pub(super) fn build_weblet_window(
    app: &AppHandle,
    label: &str,
    port: u16,
    request: &SoloOpenRequest,
    state: &SoloWindowState,
    constraints: &SoloSizeConstraints,
) -> anyhow::Result<WebviewWindow> {
    let Some(weblet) = request.weblet.as_ref() else {
        return Err(anyhow::anyhow!("weblet declaration missing"));
    };
    let context = app.state::<WindowContext>();
    let domain = request.domain.clone();
    let workspace_id = request.workspace_id.clone();
    let plugin_id = request.plugin_id.clone();
    let base_style = context.server.base_style.clone();
    let WebletWindowData {
        token,
        identity,
        asset,
        config,
        navbar_enabled,
        language,
        developer_mode,
        navbar_css,
        document_css,
    } = context
        .server
        .core
        .call_blocking(move |core| -> anyhow::Result<WebletWindowData> {
            let found = core.with_tokens(|tokens| tokens.find_by_domain(&domain));
            let Some((token, identity)) = found else {
                return Err(anyhow::anyhow!("weblet instance token missing"));
            };
            let Some(asset) = core.plugin_asset(&domain) else {
                return Err(anyhow::anyhow!("weblet plugin asset missing"));
            };
            let config =
                core.effective_plugin_config(&workspace_id, &plugin_id, &asset.meta.config);
            let navbar_enabled = crate::server::injection::effective_navbar_enabled(
                core,
                &workspace_id,
                &plugin_id,
                &asset.meta,
            );
            let language = core.current_language();
            let developer_mode = core.settings().get().developer_mode;
            let navbar_css =
                crate::server::theme::navbar_theme_css(core, &workspace_id).unwrap_or_default();
            let document_css =
                crate::server::theme::weblet_document_css(core, &workspace_id, &base_style);
            Ok(WebletWindowData {
                token,
                identity,
                asset,
                config,
                navbar_enabled,
                language,
                developer_mode,
                navbar_css,
                document_css,
            })
        })??;
    let bootstrap_json = cogx_core::contract::plugin_bootstrap_json(
        port,
        &token,
        &identity,
        &asset.meta,
        PluginTransportKind::Ipc,
        language,
        config,
        navbar_enabled,
        developer_mode,
    )?;
    let mut content = match cogx_core::weblet::load_weblet_content(&asset.directory) {
        Ok(value) => value,
        Err(error) => {
            context.server.logger().log_system(
                "warn",
                Some(&request.workspace_id),
                Some(&request.plugin_id),
                "weblet.inject",
                "LOAD_FAILED",
                Some(error.to_string().as_str()),
            );
            cogx_core::weblet::WebletInitContent::default()
        }
    };
    content.navbar_css = navbar_css;
    content.base_css = document_css;
    let script = cogx_core::weblet::build_weblet_initialization_script(
        &bootstrap_json,
        context.server.ipc_inject_script.as_str(),
        &content,
    );
    let url = weblet
        .url
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid weblet url {}: {error}", weblet.url))?;
    let mut initial_base = url.clone();
    initial_base.set_fragment(None);
    let initial_url = initial_base.as_str().to_string();
    let open_external = weblet.open_external.clone();
    let opener_app = app.clone();
    let load_token = Arc::new(AtomicU64::new(0));
    let event_token = Arc::clone(&load_token);
    let watchdog_app = app.clone();
    let watchdog_workspace = request.workspace_id.clone();
    let watchdog_plugin = request.plugin_id.clone();
    let watchdog_domain = request.domain.clone();
    let watchdog_label = label.to_string();
    let watchdog_launch_id = request.launch_id;
    let profile = cogx_core::weblet::profile_identifier(&request.workspace_id, &request.plugin_id);
    // Weblet 强制使用系统标题栏与不透明窗口，不提供透明背景能力。
    let chrome = crate::platform::window::plugin_window_chrome(true, false);
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url))
        .title(request.title.clone())
        .inner_size(state.width, state.height)
        .min_inner_size(constraints.min_width, constraints.min_height)
        .resizable(request.solo.resizable)
        .position(state.x, state.y)
        .decorations(chrome.decorations)
        .transparent(chrome.transparent)
        .background_color(super::appearance::background_color(false))
        .browser_accelerator_keys(false)
        .zoom_hotkeys_enabled(false)
        .disable_drag_drop_handler()
        .always_on_top(state.always_on_top)
        .skip_taskbar(!state.show_in_taskbar)
        .initialization_script(script)
        .profile_identifier(profile)
        .on_navigation(move |target| {
            let text = target.as_str();
            let mut target_base = target.clone();
            target_base.set_fragment(None);
            if target_base.as_str() == initial_url {
                return true;
            }
            if target.scheme() != "http" && target.scheme() != "https" {
                return target.scheme() == "about";
            }
            let external = target
                .host_str()
                .map(|host| cogx_core::weblet::host_matches_open_external(host, &open_external))
                .unwrap_or(false);
            if external {
                let _ = crate::platform::opener::open_external_url(Some(&opener_app), text);
                return false;
            }
            // 未命中应用外跳转名单的 http/https 导航一律留在 Weblet 窗口内完成。
            true
        })
        .on_page_load(move |_window, payload| {
            super::handle_page_load_event(
                &watchdog_app,
                &event_token,
                payload.event(),
                &watchdog_label,
                &watchdog_workspace,
                &watchdog_plugin,
                &watchdog_domain,
                watchdog_launch_id,
                cogx_core::contract::PAGE_LOAD_TIMEOUT_WEBLET_SECS,
            );
        });
    if let Some(user_agent) = &weblet.user_agent
        && !user_agent.trim().is_empty()
    {
        builder = builder.user_agent(user_agent);
    }
    if chrome.transparent {
        builder = builder.no_redirection_bitmap(true);
    }
    if let Some(shadow) = chrome.shadow {
        builder = builder.shadow(shadow);
    }
    let window = builder.build()?;
    Ok(window)
}
