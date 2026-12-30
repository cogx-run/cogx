use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::Request;
use axum::http::StatusCode;
use axum::response::Response;
use cogx_core::contract::WorkspaceId;
use cogx_core::file::is_file_within_root;

use super::assets;
use super::auth::HostRoute;
use super::theme;
use crate::state::ServerState;

mod pages;
mod plugin;

pub(crate) use pages::HostPage;
use pages::host_page_allowed;
pub(crate) use pages::host_page_of;
use pages::host_window_matches_page;
#[cfg(test)]
use pages::query_param;
use pages::resolve_host_page_target;

/// `cogx.fetch` 本地读取的内部标记头：存在时跳过 HTML 注入，返回原始文件内容。
pub const RAW_FETCH_HEADER: &str = "x-cogx-raw";

/// 宿主域与插件域的所有请求都落到这里，按 Host 归属分派。
pub async fn fallback(State(state): State<Arc<ServerState>>, request: Request<Body>) -> Response {
    let route = match request.extensions().get::<HostRoute>() {
        Some(value) => value.clone(),
        None => return assets::status_response(StatusCode::BAD_REQUEST),
    };
    match route {
        HostRoute::Host => handle_host_page(&state, request).await,
        HostRoute::Plugin { domain, .. } => plugin::handle_plugin(&state, domain, request).await,
    }
}

// 宿主域静态资源：所有页面共用宿主根，HTML 只放行 7 个入口，并按窗口令牌校验页面归属。
async fn handle_host_page(state: &Arc<ServerState>, request: Request<Body>) -> Response {
    let policy = cogx_core::csp::host_csp(state.port);
    let path = request.uri().path().to_string();
    // CogX 基础样式路由：宿主 UI 固定在 head 最前加载，不随 UI 与主题切换变化。
    if path == theme::HOST_BASE_STYLE_ROUTE {
        return theme::serve_base_style(state, request.method(), &policy);
    }
    // 主题只读资源路由：宿主域路径包含页面作用域、归属工作区/控制中心与主题标识。
    if theme::is_theme_path(&path) {
        let segments = match theme::decode_theme_segments(&path) {
            Some(value) => value,
            None => return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy),
        };
        if segments.len() < 4 {
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        }
        let page_scope = segments[0].as_str();
        let owner = segments[1].as_str();
        let theme_id = segments[2].as_str();
        let relative = segments[3..].join("/");
        if !theme::is_allowed_theme_asset(&relative) {
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        }
        let workspace_id = if owner == "cogx-control" {
            None
        } else {
            match WorkspaceId::parse(owner) {
                Ok(value) => Some(value),
                Err(_) => {
                    return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
                }
            }
        };
        let Some(page) = HostPage::from_theme_scope(page_scope) else {
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        };
        if page != HostPage::Control && workspace_id.is_none() && page != HostPage::Dialog {
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        }
        return theme::serve_theme_asset(
            state,
            workspace_id.as_ref(),
            theme_id,
            &relative,
            request,
        )
        .await;
    }
    // 宿主域只开放 /__plugin_api/ws 与上传路由（独立路由）；其余保留路径一律 404。
    if path == "/__plugin_api" || path.starts_with("/__plugin_api/") {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    // 程序启动器缓存图标：只读返回缓存目录中的 PNG，缺失返回 404。
    if let Some(launcher_id) = cogx_core::launcher::parse_launcher_icon_path(&path) {
        return serve_launcher_icon(state, &launcher_id, request.method(), &policy);
    }
    let host_root = state.host_root();
    let relative = match cogx_core::file::decode_static_path(&path) {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy),
    };
    if !host_page_allowed(&relative) {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    if !is_file_within_root(&host_root, &relative) {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    let head_only = request.method() == axum::http::Method::HEAD;
    // 脚本、样式、图片等静态资源不注入令牌，只有顶层宿主 HTML 页面才注入引导数据。
    if !relative.to_ascii_lowercase().ends_with(".html") {
        return serve_static(
            state, &host_root, &policy, "", "", request, head_only, false,
        )
        .await;
    }
    let query = request.uri().query().map(|value| value.to_string());
    let target = match resolve_host_page_target(&relative, query.as_deref()) {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::FORBIDDEN), &policy),
    };
    let identity_label = target.window_label.clone();
    let identity = match state
        .core
        .call(move |core| core.host_window_identity(&identity_label))
        .await
    {
        Ok(value) => value,
        Err(error) => {
            crate::state::log_core_call_failure(state, "http.host.identity", &error);
            return with_policy(assets::status_response(StatusCode::FORBIDDEN), &policy);
        }
    };
    let (token, identity) = match identity {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::FORBIDDEN), &policy),
    };
    // 令牌身份必须与请求页面及定位参数匹配，不能拿其他窗口或别的工作区令牌注入。
    if !host_window_matches_page(&target, &identity) {
        return with_policy(assets::status_response(StatusCode::FORBIDDEN), &policy);
    }
    let bootstrap = match cogx_core::contract::host_bootstrap_json(state.port, token.as_str()) {
        Ok(value) => value,
        Err(error) => {
            let message = error.to_string();
            state.logger().log_system(
                "error",
                None,
                None,
                "http.host",
                "INTERNAL",
                Some(message.as_str()),
            );
            return with_policy(
                assets::status_response(StatusCode::INTERNAL_SERVER_ERROR),
                &policy,
            );
        }
    };
    let base_link =
        cogx_core::html_inject::build_base_link_tag(&theme::host_base_style_link(state.port));
    let injection = format!(
        "{base_link}{}",
        cogx_core::html_inject::build_host_injection(&bootstrap)
    );
    // 控制中心初始 HTML 跟随 Rust 保存的主题上下文，重开时直接加载当前区域主题。
    let theme_workspace = if target.page == HostPage::Control {
        let guard = cogx_core::lock_recover(&state.control_theme_context);
        guard.effective_workspace().cloned()
    } else {
        target
            .workspace_id
            .clone()
            .or_else(|| identity.workspace_id().cloned())
    };
    let owner = match &theme_workspace {
        Some(workspace_id) => workspace_id.as_str().to_string(),
        None => "cogx-control".to_string(),
    };
    let links = theme::host_theme_links(state, target.page, &owner, theme_workspace.as_ref()).await;
    let head_injection = cogx_core::html_inject::build_theme_link_tags(&links);
    serve_static(
        state,
        &host_root,
        &policy,
        &injection,
        &head_injection,
        request,
        head_only,
        false,
    )
    .await
}

// 公共静态资源出口：根路径改写为 index.html，交给 ServeDir 并按策略完成注入与响应头处理。
#[allow(clippy::too_many_arguments)]
async fn serve_static(
    state: &ServerState,
    base_dir: &std::path::Path,
    policy: &str,
    injection: &str,
    head_injection: &str,
    mut request: Request<Body>,
    head_only: bool,
    no_store: bool,
) -> Response {
    if request.uri().path() == "/" {
        replace_path(&mut request, "/index.html");
    }
    if no_store {
        let headers = request.headers_mut();
        headers.remove(axum::http::header::IF_NONE_MATCH);
        headers.remove(axum::http::header::IF_MODIFIED_SINCE);
        headers.remove(axum::http::header::IF_RANGE);
    }
    let request_path = request.uri().path().to_string();
    let response = assets::serve_dir(base_dir, request, &state.logger()).await;
    let mut response = assets::finalize_response(
        response,
        &state.logger(),
        policy,
        injection,
        head_injection,
        head_only,
        no_store,
    )
    .await;
    apply_static_cache_headers(&mut response, &request_path, no_store);
    response
}

// 静态资源缓存策略：带 hash 的 /assets/* 长期 immutable；主题与基础样式 no-cache 交给 ETag 304 校验。
fn apply_static_cache_headers(response: &mut Response, path: &str, no_store: bool) {
    if no_store || response.status() != axum::http::StatusCode::OK {
        return;
    }
    let value = if path.starts_with("/assets/") {
        Some("public, max-age=31536000, immutable")
    } else if path.ends_with(".css") {
        Some("no-cache")
    } else {
        None
    };
    if let Some(value) = value {
        response.headers_mut().insert(
            axum::http::header::CACHE_CONTROL,
            axum::http::HeaderValue::from_static(value),
        );
    }
}

// 程序启动器缓存图标：从 `cache/launchers/icons/<id>.png` 读取并返回，缺失返回 404。
fn serve_launcher_icon(
    state: &ServerState,
    launcher_id: &str,
    method: &axum::http::Method,
    policy: &str,
) -> Response {
    let icon_path = state
        .cache_root
        .join("launchers")
        .join("icons")
        .join(format!("{launcher_id}.png"));
    let bytes = match cogx_fs::read(&icon_path) {
        Ok(value) => value,
        Err(_) => return with_policy(assets::status_response(StatusCode::NOT_FOUND), policy),
    };
    let body = if method == axum::http::Method::HEAD {
        Body::empty()
    } else {
        Body::from(bytes)
    };
    let mut response = Response::new(body);
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static("image/png"),
    );
    headers.insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-cache"),
    );
    with_policy(response, policy)
}

// 给响应补上对应域的内容安全策略头。
fn with_policy(mut response: Response, policy: &str) -> Response {
    if let Ok(value) = axum::http::HeaderValue::from_str(policy) {
        response
            .headers_mut()
            .insert("content-security-policy", value);
    }
    response
}

// 把根路径与重写路径写回请求 URI，供 ServeDir 定位实际文件。
fn replace_path(request: &mut Request<Body>, path: &str) {
    if let Ok(uri) = path.parse::<axum::http::Uri>() {
        *request.uri_mut() = uri;
    }
}

#[cfg(test)]
mod tests;
