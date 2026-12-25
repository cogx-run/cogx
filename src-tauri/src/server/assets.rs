use std::path::Path;

use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header::CONTENT_LENGTH;
use axum::http::header::CONTENT_TYPE;
use axum::response::Response;
use tower::ServiceExt;
use tower_http::services::ServeDir;

use cogx_core::logs::JsonlLogger;

/// 交给 tower-http 的 `ServeDir` 端出静态资源，自动处理 Content-Type、ETag、Range 与 304。
pub async fn serve_dir(base_dir: &Path, request: Request<Body>, logger: &JsonlLogger) -> Response {
    let service = ServeDir::new(base_dir).append_index_html_on_directories(false);
    let response = match service.oneshot(request).await {
        Ok(value) => value,
        Err(_) => return status_response(StatusCode::INTERNAL_SERVER_ERROR),
    };
    if response.status().is_server_error() {
        logger.log_system(
            "error",
            None,
            None,
            "http.static",
            "INTERNAL",
            Some(format!("static response status {}", response.status().as_u16()).as_str()),
        );
    }
    let (parts, body) = response.into_parts();
    Response::from_parts(parts, Body::new(body))
}

/// 生成不带宽度的空响应。
pub fn status_response(status: StatusCode) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = status;
    response
}

/// 处理静态响应：附 CSP；HTML 导航统一在文档开头注入，静态资源原样透传。
pub async fn finalize_response(
    response: Response,
    logger: &JsonlLogger,
    policy: &str,
    injection: &str,
    head_injection: &str,
    head_only: bool,
    no_store: bool,
) -> Response {
    let (mut parts, body) = response.into_parts();
    let content_type = match parts
        .headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
    {
        Some(value) => value.to_ascii_lowercase(),
        None => String::new(),
    };
    let is_html = content_type.starts_with("text/html");
    if let Ok(value) = axum::http::HeaderValue::from_str(policy) {
        parts.headers.insert("content-security-policy", value);
    }
    // injection 为空表示原始读取请求（cogx.fetch 本地读取），跳过注入保留原文件内容。
    let should_inject =
        is_html && !head_only && parts.status == StatusCode::OK && !injection.is_empty();
    if should_inject {
        let bytes = match axum::body::to_bytes(body, MAX_HTML_BYTES).await {
            Ok(value) => value,
            Err(error) => {
                let message = error.to_string();
                logger.log_system(
                    "error",
                    None,
                    None,
                    "http.inject",
                    "INTERNAL",
                    Some(message.as_str()),
                );
                return status_response(StatusCode::INTERNAL_SERVER_ERROR);
            }
        };
        let rewritten = cogx_core::html_inject::inject_html(&bytes, injection);
        let rewritten = cogx_core::html_inject::inject_head_html(&rewritten, head_injection);
        // 注入后原长度与校验头失效，统一改成不缓存。
        parts.headers.remove(CONTENT_LENGTH);
        parts.headers.remove(axum::http::header::ETAG);
        parts.headers.remove(axum::http::header::LAST_MODIFIED);
        parts.headers.remove(axum::http::header::ACCEPT_RANGES);
        parts.headers.insert(
            axum::http::header::CACHE_CONTROL,
            axum::http::HeaderValue::from_static("no-store"),
        );
        parts.headers.insert(
            axum::http::header::REFERRER_POLICY,
            axum::http::HeaderValue::from_static("no-referrer"),
        );
        return Response::from_parts(parts, Body::from(rewritten));
    }
    if is_html {
        // HTML 响应一律不缓存并去掉校验头，避免导航注入版与原始版在同一 URL 上留下两套可复用响应。
        parts.headers.remove(axum::http::header::ETAG);
        parts.headers.remove(axum::http::header::LAST_MODIFIED);
        parts.headers.remove(axum::http::header::ACCEPT_RANGES);
        parts.headers.insert(
            axum::http::header::CACHE_CONTROL,
            axum::http::HeaderValue::from_static("no-store"),
        );
        parts.headers.insert(
            axum::http::header::REFERRER_POLICY,
            axum::http::HeaderValue::from_static("no-referrer"),
        );
    }
    // 自动重载期间所有插件资源统一 no-store，去掉校验头避免命中缓存或 304。
    if no_store {
        parts.headers.remove(axum::http::header::ETAG);
        parts.headers.remove(axum::http::header::LAST_MODIFIED);
        parts.headers.remove(axum::http::header::ACCEPT_RANGES);
        parts.headers.insert(
            axum::http::header::CACHE_CONTROL,
            axum::http::HeaderValue::from_static("no-store"),
        );
    }
    Response::from_parts(parts, body)
}

/// 读取 HTML 做注入时的体积上限，超限按内部错误处理。
const MAX_HTML_BYTES: usize = 64 * 1024 * 1024;
