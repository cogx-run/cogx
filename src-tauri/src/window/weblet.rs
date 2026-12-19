//! Weblet 远程窗口：远程页面加载、引擎级初始化脚本注入、独立站点数据与跳转白名单。

use std::fs;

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

// 组装 Weblet 初始化脚本：顶层帧守卫 + 临时引导数据 + IPC 注入脚本，执行后立即清理引导全局。
pub(super) fn build_weblet_initialization_script(bootstrap_json: &str, ipc_script: &str) -> String {
    let literal = match serde_json::to_string(bootstrap_json) {
        Ok(value) => value,
        Err(_) => "\"\"".to_string(),
    };
    let literal = literal
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029");
    format!(
        "(function () {{\n  try {{ if (window.top !== window) {{ return; }} }} catch (_) {{ return; }}\n  Object.defineProperty(window, \"__COGX_IPC_BOOTSTRAP__\", {{\n    value: {literal},\n    configurable: true,\n    enumerable: false,\n    writable: false\n  }});\n  try {{\n{ipc_script}\n  }} finally {{\n    try {{ delete window.__COGX_IPC_BOOTSTRAP__; }} catch (_) {{}}\n  }}\n}})();"
    )
}

/// 创建 Weblet 远程窗口：系统边框、透明背景、初始化脚本与 profile 站点数据隔离。
pub(super) fn build_weblet_window(
    app: &AppHandle,
    label: &str,
    port: u16,
    request: &SoloOpenRequest,
    state: &SoloWindowState,
    transparent: bool,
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
    let index_html: Vec<u8> = fs::read(asset.directory.join("index.html")).unwrap_or_default();
    let body_html = cogx_core::weblet::extract_body_html(&index_html);
    let bootstrap_json = crate::server::route::build_plugin_bootstrap_json(
        port,
        &token,
        &identity,
        &asset.meta,
        PluginTransportKind::Ipc,
        Some(body_html),
    )?;
    let script = build_weblet_initialization_script(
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
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(url))
        .title(request.title.clone())
        .inner_size(state.width, state.height)
        .min_inner_size(constraints.min_width, constraints.min_height)
        .position(state.x, state.y)
        .decorations(true)
        .transparent(transparent)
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

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::build_weblet_initialization_script;

    // 覆盖：初始化脚本带顶层帧守卫、引导数据字面量与清理逻辑，并内联 IPC 脚本。
    #[test]
    fn composes_weblet_initialization_script() {
        let script = build_weblet_initialization_script(
            r#"{"role":"plugin","token":"abc"}"#,
            "window.__ipcLoaded = true;",
        );
        assert!(script.contains("window.top !== window"));
        assert!(script.contains("__COGX_IPC_BOOTSTRAP__"));
        assert!(script.contains("window.__ipcLoaded = true;"));
        assert!(script.contains("delete window.__COGX_IPC_BOOTSTRAP__"));
        assert!(script.contains(r#"\"role\":\"plugin\""#));
    }
}
