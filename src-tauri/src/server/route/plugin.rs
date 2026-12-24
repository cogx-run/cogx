// 插件域请求：按 Host 定位运行实例与插件目录，处理主题资源、注入脚本与静态页面。

use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use axum::http::header::CONTENT_TYPE;
use axum::response::Response;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginTransportKind;
use cogx_core::contract::WorkspaceId;
use cogx_core::file::is_file_within_root;
use cogx_core::plugin::has_reserved_entry;

use super::RAW_FETCH_HEADER;
use super::serve_static;
use super::with_policy;
use crate::server::assets;
use crate::server::theme;
use crate::state::ServerState;

// 插件域资源：先按 Host 确认运行实例与插件目录，再放行注入脚本或静态资源。
// 静态资源线路按设计不逐请求校验令牌，以域与运行实例为边界。
pub(super) async fn handle_plugin(
    state: &Arc<ServerState>,
    domain: String,
    request: Request<Body>,
) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();

    // Host 唯一确定实例：按域一次取出令牌与身份快照，再取对应插件目录与元数据。
    let lookup_domain = domain.clone();
    let found = state
        .core
        .call_blocking(move |core| {
            let tokens = core
                .tokens()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            tokens.find_by_domain(&lookup_domain)
        })
        .unwrap_or(None);
    let Some((token, instance)) = found else {
        return assets::status_response(StatusCode::NOT_FOUND);
    };
    let Some(workspace_id) = instance.workspace_id().cloned() else {
        return assets::status_response(StatusCode::NOT_FOUND);
    };
    let Some(plugin_id) = instance.plugin_id() else {
        return assets::status_response(StatusCode::NOT_FOUND);
    };
    let policy = cogx_core::csp::plugin_csp(state.port);
    // 插件域主题只读资源路由：Host 已确定工作区，路径只需主题标识与资源路径。
    if theme::is_theme_path(&path) {
        let segments = match theme::decode_theme_segments(&path) {
            Some(value) => value,
            None => return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy),
        };
        if segments.len() < 2 {
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        }
        let theme_id = segments[0].as_str();
        let relative = segments[1..].join("/");
        if !theme::is_allowed_theme_asset(&relative) {
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        }
        return theme::serve_theme_asset(state, Some(&workspace_id), theme_id, &relative, request)
            .await;
    }
    let asset_domain = domain.clone();
    let asset = state
        .core
        .call_blocking(move |core| core.plugin_asset(&asset_domain))
        .unwrap_or(None);
    let asset = match asset {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy),
    };
    let plugin_dir = asset.directory;
    // 防御：扫描阶段已拒绝，这里再挡一次目录内出现保留项的情况。
    if has_reserved_entry(&plugin_dir) {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }

    // 唯一的插件域保留路径：注入脚本本身；未登记或已过期实例不发放。
    if path == "/__plugin_api/inject.js" {
        if method != axum::http::Method::GET && method != axum::http::Method::HEAD {
            return with_policy(
                assets::status_response(StatusCode::METHOD_NOT_ALLOWED),
                &policy,
            );
        }
        let body = if method == axum::http::Method::HEAD {
            Body::empty()
        } else {
            Body::from(state.inject_script.clone())
        };
        let mut response = Response::new(body);
        response.headers_mut().insert(
            CONTENT_TYPE,
            axum::http::HeaderValue::from_static("text/javascript; charset=utf-8"),
        );
        response.headers_mut().insert(
            CACHE_CONTROL,
            axum::http::HeaderValue::from_static("no-store"),
        );
        return with_policy(response, &policy);
    }
    // 插件目录里的 __plugin_api 不参与路由。
    if path == "/__plugin_api" || path.starts_with("/__plugin_api/") {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }

    let relative = match cogx_core::file::decode_static_path(&path) {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy),
    };
    if !is_file_within_root(&plugin_dir, &relative) {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    // cogx.fetch 本地读取带内部标记头：跳过引导数据注入，返回原始文件内容。
    let raw_fetch = request.headers().get(RAW_FETCH_HEADER).is_some();
    // 只有 HTML 才需要引导数据；图片、脚本、样式等静态资源直接透传，避免白算 bootstrap。
    let lower_relative = relative.to_ascii_lowercase();
    let is_html_candidate =
        path == "/" || lower_relative.ends_with(".html") || lower_relative.ends_with(".htm");
    let bootstrap_meta = asset.meta.clone();
    let bootstrap_workspace = workspace_id.clone();
    let bootstrap_plugin = plugin_id.clone();
    let (navbar_enabled, config, language) = state
        .core
        .call_blocking(move |core| {
            let navbar = crate::server::injection::effective_navbar_enabled(
                core,
                &bootstrap_workspace,
                &bootstrap_plugin,
                &bootstrap_meta,
            );
            let config = core.effective_plugin_config(
                &bootstrap_workspace,
                &bootstrap_plugin,
                &bootstrap_meta.config,
            );
            let language = core.current_language();
            (navbar, config, language)
        })
        .unwrap_or_else(|_| (false, cogx_core::contract::PluginConfig::default(), None));
    let injection = if raw_fetch || !is_html_candidate {
        String::new()
    } else {
        let bootstrap = match cogx_core::contract::plugin_bootstrap_json(
            state.port,
            &token,
            &instance,
            &asset.meta,
            PluginTransportKind::Ws,
            language,
            config,
            navbar_enabled,
        ) {
            Ok(value) => value,
            Err(error) => {
                let message = error.to_string();
                state.logger().log_system(
                    "error",
                    Some(&workspace_id),
                    Some(&plugin_id),
                    "http.plugin",
                    "INTERNAL",
                    Some(message.as_str()),
                );
                return with_policy(
                    assets::status_response(StatusCode::INTERNAL_SERVER_ERROR),
                    &policy,
                );
            }
        };
        cogx_core::html_inject::build_plugin_injection(&bootstrap)
    };
    let head_injection = if raw_fetch || !is_html_candidate {
        String::new()
    } else {
        let link_domain = domain.clone();
        let link_workspace = workspace_id.clone();
        let links = state
            .core
            .call_blocking(move |core| {
                theme::plugin_theme_links(core, &link_domain, &link_workspace)
            })
            .unwrap_or_default();
        cogx_core::html_inject::build_theme_link_tags(&links)
    };
    let head_only = method == axum::http::Method::HEAD;
    // 开启自动重载的插件统一 no-store，并忽略条件请求，保证保存后刷新拿到新资源。
    let auto_reload = plugin_auto_reload(state, &workspace_id, &plugin_id);
    serve_static(
        state,
        &plugin_dir,
        &policy,
        &injection,
        &head_injection,
        request,
        head_only,
        auto_reload,
    )
    .await
}

// 判断插件是否开启了源码变化自动重载。
fn plugin_auto_reload(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> bool {
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    state
        .core
        .call_blocking(move |core| match core.workspace_runtime(&workspace_id) {
            Ok(runtime) => runtime.entry_auto_reload(&plugin_id),
            Err(_) => false,
        })
        .unwrap_or(false)
}
