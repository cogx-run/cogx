//! Weblet 远程窗口：远程页面加载、引擎级初始化脚本注入、独立站点数据与跳转白名单。

use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;

use cogx_core::contract::PluginTransportKind;
use cogx_core::contract::SoloWindowState;
use cogx_core::window_state::SoloSizeConstraints;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindow;
use tauri::WebviewWindowBuilder;
use tauri::webview::PageLoadEvent;

use super::WindowContext;
use super::solo::SoloOpenRequest;

/// 创建 Weblet 远程窗口：系统边框、透明背景、初始化脚本与 profile 站点数据隔离。
pub(super) fn build_weblet_window(
    app: &AppHandle,
    label: &str,
    port: u16,
    request: &SoloOpenRequest,
    state: &SoloWindowState,
    constraints: &SoloSizeConstraints,
    window_background: tauri::window::Color,
) -> anyhow::Result<WebviewWindow> {
    let Some(weblet) = request.weblet.as_ref() else {
        return Err(anyhow::anyhow!("weblet declaration missing"));
    };
    let context = app.state::<WindowContext>();
    let domain = request.domain.clone();
    let workspace_id = request.workspace_id.clone();
    let plugin_id = request.plugin_id.clone();
    let (token, identity, asset, config, navbar_enabled, language, navbar_css) = context
        .server
        .core
        .call_blocking(move |core| -> anyhow::Result<_> {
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
            let navbar_css =
                crate::server::theme::navbar_theme_css(core, &workspace_id).unwrap_or_default();
            Ok((
                token,
                identity,
                asset,
                config,
                navbar_enabled,
                language,
                navbar_css,
            ))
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
    let stay_in_window = weblet.stay_in_window.clone();
    let opener_app = app.clone();
    let load_token = Arc::new(AtomicU64::new(0));
    let event_token = Arc::clone(&load_token);
    let watchdog_app = app.clone();
    let watchdog_workspace = request.workspace_id.clone();
    let watchdog_plugin = request.plugin_id.clone();
    let watchdog_domain = request.domain.clone();
    let watchdog_label = label.to_string();
    let profile = cogx_core::weblet::profile_identifier(&request.workspace_id, &request.plugin_id);
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url))
        .title(request.title.clone())
        .inner_size(state.width, state.height)
        .min_inner_size(constraints.min_width, constraints.min_height)
        .position(state.x, state.y)
        .decorations(true)
        .transparent(true)
        .background_color(window_background)
        .always_on_top(state.always_on_top)
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler()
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
            let allowed = target
                .host_str()
                .map(|host| cogx_core::weblet::host_matches_stay_in_window(host, &stay_in_window))
                .unwrap_or(false);
            if allowed {
                return true;
            }
            let _ = crate::platform::opener::open_external_url(Some(&opener_app), text);
            false
        })
        .on_page_load(move |_window, payload| {
            let generation = event_token.fetch_add(1, Ordering::SeqCst) + 1;
            if payload.event() != PageLoadEvent::Started {
                return;
            }
            let app = watchdog_app.clone();
            let workspace_id = watchdog_workspace.clone();
            let plugin_id = watchdog_plugin.clone();
            let domain = watchdog_domain.clone();
            let label = watchdog_label.clone();
            let token = Arc::clone(&event_token);
            tauri::async_runtime::spawn(async move {
                let seconds = cogx_core::contract::PAGE_LOAD_TIMEOUT_WEBLET_SECS;
                tokio::time::sleep(Duration::from_secs(seconds)).await;
                if token.load(Ordering::SeqCst) != generation {
                    return;
                }
                if app.get_webview_window(&label).is_none() {
                    return;
                }
                let seconds_text = seconds.to_string();
                let detail = crate::i18n::text_with(
                    super::current_language(&app),
                    "fault.pageLoadTimeout",
                    &[("seconds", seconds_text.as_str())],
                );
                super::report_page_load_fault(&app, workspace_id, plugin_id, domain, detail).await;
            });
        });
    if let Some(user_agent) = &weblet.user_agent
        && !user_agent.trim().is_empty()
    {
        builder = builder.user_agent(user_agent);
    }
    let window = builder.build()?;
    Ok(window)
}
