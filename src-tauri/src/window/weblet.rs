//! Weblet 远程窗口：远程页面加载、引擎级初始化脚本注入、独立站点数据与跳转白名单。

use cogx_core::contract::PluginTransportKind;
use cogx_core::contract::SoloWindowState;
use cogx_core::window_state::SoloSizeConstraints;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindow;
use tauri::WebviewWindowBuilder;
use tauri_plugin_opener::OpenerExt;

use super::WindowContext;
use super::solo::SoloOpenRequest;

/// 创建 Weblet 远程窗口：系统边框、透明背景、初始化脚本与 profile 站点数据隔离。
pub(super) fn build_weblet_window(
    app: &AppHandle,
    label: &str,
    port: u16,
    request: &SoloOpenRequest,
    state: &SoloWindowState,
    appearance_css: &str,
    constraints: &SoloSizeConstraints,
) -> anyhow::Result<WebviewWindow> {
    let Some(weblet) = request.weblet.as_ref() else {
        return Err(anyhow::anyhow!("weblet declaration missing"));
    };
    let context = app.state::<WindowContext>();
    let found = {
        let tokens = match context.server.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.find_by_domain(&request.domain)
    };
    let Some((token, identity)) = found else {
        return Err(anyhow::anyhow!("weblet instance token missing"));
    };
    let asset = {
        let assets = match context.server.plugin_assets.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        assets.get(&request.domain).cloned()
    };
    let Some(asset) = asset else {
        return Err(anyhow::anyhow!("weblet plugin asset missing"));
    };
    let config = context.server.effective_plugin_config(
        &request.workspace_id,
        &request.plugin_id,
        &asset.meta.config,
    );
    let bootstrap_json = cogx_core::contract::plugin_bootstrap_json(
        port,
        &token,
        &identity,
        &asset.meta,
        PluginTransportKind::Ipc,
        context.server.current_language(),
        config,
    )?;
    let script = cogx_core::weblet::build_initialization_script(
        &bootstrap_json,
        context.server.ipc_inject_script.as_str(),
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
    let profile = cogx_core::weblet::profile_identifier(&request.workspace_id, &request.plugin_id);
    let appearance_script = super::appearance::initialization_script(appearance_css);
    let page_load = super::solo::page_load_hook(app, &request.domain);
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url))
        .title(request.title.clone())
        .inner_size(state.width, state.height)
        .min_inner_size(constraints.min_width, constraints.min_height)
        .position(state.x, state.y)
        .decorations(true)
        .transparent(true)
        .always_on_top(state.always_on_top)
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler()
        .initialization_script(script)
        .initialization_script(appearance_script)
        .on_page_load(page_load)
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
            let _ = opener_app.opener().open_url(text.to_string(), None::<&str>);
            false
        });
    if let Some(user_agent) = &weblet.user_agent
        && !user_agent.trim().is_empty()
    {
        builder = builder.user_agent(user_agent);
    }
    let window = builder.build()?;
    Ok(window)
}
