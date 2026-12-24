//! 主题样式注入与只读资源路由：宿主页与插件页按作用域加载主题 CSS，导航栏样式由 Rust 内联资源。

use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use axum::http::header::CONTENT_SECURITY_POLICY;
use axum::response::Response;

use cogx_core::contract::WorkspaceId;
use cogx_core::file::is_file_within_root;
use cogx_core::file::validate_relative_path;
use cogx_core::runtime::state::CoreRuntime;

use super::assets;
use crate::state::ServerState;

/// 宿主页主题链接：按页面作用域与工作区上下文解析当前主题并拼出样式地址。
pub async fn host_theme_links(
    state: &ServerState,
    page_scope: &str,
    owner: &str,
    workspace_id: Option<&WorkspaceId>,
    target: &str,
) -> Vec<String> {
    let theme = match workspace_id {
        Some(id) => {
            let id = id.clone();
            state
                .core
                .call(move |core| core.resolve_workspace_theme(&id))
                .await
                .unwrap_or(None)
        }
        None => state
            .core
            .call(|core| core.resolve_control_theme())
            .await
            .unwrap_or(None),
    };
    let Some(theme) = theme else {
        return Vec::new();
    };
    let mut paths: Vec<String> = Vec::new();
    paths.extend(theme.meta.style.common.iter().cloned());
    match target {
        "control" => paths.extend(theme.meta.style.control.iter().cloned()),
        "workspace" => paths.extend(theme.meta.style.workspace.iter().cloned()),
        "dock" => paths.extend(theme.meta.style.dock.iter().cloned()),
        "presets" => paths.extend(theme.meta.style.presets.iter().cloned()),
        "dialog" => paths.extend(theme.meta.style.dialog.iter().cloned()),
        _ => {}
    }
    let base = format!(
        "http://cogx.localhost:{}/__cogx_theme/{}/{}/{}/",
        state.port, page_scope, owner, theme.theme_id
    );
    paths
        .iter()
        .map(|path| format!("{base}{}", normalize_relative(path)))
        .collect()
}

/// 一般插件页主题链接：公共 CSS 加 `plugin` 专属 CSS，使用插件域同源地址。
pub fn plugin_theme_links(
    core: &CoreRuntime,
    plugin_domain: &str,
    workspace_id: &WorkspaceId,
) -> Vec<String> {
    let Some(theme) = core.resolve_workspace_theme(workspace_id) else {
        return Vec::new();
    };
    let base = format!("http://{plugin_domain}/__cogx_theme/{}/", theme.theme_id);
    let mut paths: Vec<String> = Vec::new();
    paths.extend(theme.meta.style.common.iter().cloned());
    paths.extend(theme.meta.style.plugin.iter().cloned());
    paths
        .iter()
        .map(|path| format!("{base}{}", normalize_relative(path)))
        .collect()
}

/// 读取工作区当前主题的导航栏样式，并把相对 url() 资源内联成 data URL。
pub fn navbar_theme_css(core: &CoreRuntime, workspace_id: &WorkspaceId) -> Option<String> {
    let theme = core.resolve_workspace_theme(workspace_id)?;
    let relative = theme.meta.style.navbar.as_deref()?;
    let normalized = normalize_relative(relative);
    let path = theme.directory.join(normalized);
    let css = cogx_fs::read_to_string(&path).ok()?;
    Some(cogx_core::inline_css_url_assets(&theme.directory, &css))
}

/// 处理 `/__cogx_theme/` 只读资源请求：按可见主题目录读取文件并附带安全响应头。
pub async fn serve_theme_asset(
    state: &Arc<ServerState>,
    workspace_id: Option<&WorkspaceId>,
    theme_id: &str,
    relative: &str,
    mut request: Request<Body>,
) -> Response {
    let lookup_workspace = workspace_id.cloned();
    let lookup_theme = theme_id.to_string();
    let theme = match state
        .core
        .call(move |core| core.resolve_visible_theme(lookup_workspace.as_ref(), &lookup_theme))
        .await
        .unwrap_or(None)
    {
        Some(value) => value,
        None => return assets::status_response(StatusCode::NOT_FOUND),
    };
    let normalized = match validate_relative_path(relative) {
        Ok(value) => value,
        Err(_) => return assets::status_response(StatusCode::NOT_FOUND),
    };
    if !is_file_within_root(&theme.directory, &normalized) {
        return assets::status_response(StatusCode::NOT_FOUND);
    }
    let rewritten_uri = format!("/{normalized}");
    let mut parts = request.uri().clone().into_parts();
    parts.path_and_query = match rewritten_uri.parse() {
        Ok(value) => Some(value),
        Err(_) => return assets::status_response(StatusCode::BAD_REQUEST),
    };
    let Ok(uri) = axum::http::Uri::from_parts(parts) else {
        return assets::status_response(StatusCode::BAD_REQUEST);
    };
    *request.uri_mut() = uri;
    let mut response = assets::serve_dir(&theme.directory, request, &state.logger()).await;
    let headers = response.headers_mut();
    headers.insert(
        "x-content-type-options",
        axum::http::HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-cache"),
    );
    if normalized.to_ascii_lowercase().ends_with(".svg")
        || normalized.to_ascii_lowercase().ends_with(".html")
    {
        headers.insert(
            CONTENT_SECURITY_POLICY,
            axum::http::HeaderValue::from_static("default-src 'none'; sandbox"),
        );
    }
    response
}

/// 把 meta 里的 `./x.css` 规范化为主题包内路径。
pub fn normalize_relative(path: &str) -> &str {
    path.trim().strip_prefix("./").unwrap_or(path.trim())
}

/// 判断路径是否属于主题资源前缀。
pub fn is_theme_path(path: &str) -> bool {
    path == "/__cogx_theme" || path.starts_with("/__cogx_theme/")
}

/// 把绝对路径后的剩余部分按 `/` 拆段并做百分号解码。
pub fn decode_theme_segments(path: &str) -> Option<Vec<String>> {
    let rest = path.strip_prefix("/__cogx_theme/")?;
    let mut segments: Vec<String> = Vec::new();
    for raw in rest.split('/') {
        if raw.is_empty() {
            continue;
        }
        let decoded = percent_encoding::percent_decode_str(raw)
            .decode_utf8()
            .ok()?;
        segments.push(decoded.into_owned());
    }
    Some(segments)
}

/// 校验主题文件路径是否在允许的静态资源扩展名内。
pub fn is_allowed_theme_asset(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let extension = match lower.rsplit_once('.') {
        Some((_, value)) => value,
        None => return false,
    };
    matches!(
        extension,
        "css"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "avif"
            | "svg"
            | "ico"
            | "woff"
            | "woff2"
            | "ttf"
            | "otf"
            | "md"
            | "html"
    )
}
