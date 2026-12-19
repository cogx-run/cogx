use std::path::Path;

use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header::CONTENT_LENGTH;
use axum::http::header::CONTENT_TYPE;
use axum::response::Response;
use cogx_core::plugin::RESERVED_API_SEGMENT;
use percent_encoding::percent_decode_str;
use tower::ServiceExt;
use tower_http::services::ServeDir;

use crate::log::JsonlLogger;

/// 解码并校验请求路径，返回资源根内的相对路径；不合法返回 None。
///
/// 规则：拒绝 `..`、`.`、任意以点开头的段、空段、反斜杠、NUL 与保留段 `__cogxapi`；
/// 根路径 `/` 映射到 `index.html`，目录路径（结尾 `/`）直接拒绝。
pub fn decode_relative_path(raw_path: &str) -> Option<String> {
    if !raw_path.starts_with('/') {
        return None;
    }
    let decoded = match percent_decode_str(raw_path).decode_utf8() {
        Ok(value) => value,
        Err(_) => return None,
    };
    if decoded.contains('\0') || decoded.contains('\\') {
        return None;
    }
    let trimmed = decoded.strip_prefix('/')?;
    if trimmed.is_empty() {
        return Some("index.html".to_string());
    }
    if trimmed.ends_with('/') {
        return None;
    }
    for segment in trimmed.split('/') {
        // 点文件护盾：`.`、`..` 与任意以点开头的段一律拒绝。
        if segment.is_empty() || segment.starts_with('.') {
            return None;
        }
        if segment == RESERVED_API_SEGMENT {
            return None;
        }
    }
    Some(trimmed.to_string())
}

/// 交给 tower-http 的 `ServeDir` 端出静态资源，自动处理 Content-Type、ETag、Range 与 304。
pub async fn serve_dir(base_dir: &Path, request: Request<Body>) -> Response {
    let service = ServeDir::new(base_dir).append_index_html_on_directories(false);
    let response = match service.oneshot(request).await {
        Ok(value) => value,
        Err(_) => return status_response(StatusCode::INTERNAL_SERVER_ERROR),
    };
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
        let rewritten = super::inject::inject_html(&bytes, injection);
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

// ============================================================================
// 单元测试
// ============================================================================

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::decode_relative_path;

    // 覆盖：合法路径百分号解码，根路径映射为 index.html。
    #[test]
    fn decodes_valid_paths_and_maps_root() {
        assert_eq!(decode_relative_path("/").as_deref(), Some("index.html"));
        assert_eq!(
            decode_relative_path("/assets/a%20b.js").as_deref(),
            Some("assets/a b.js")
        );
        assert_eq!(
            decode_relative_path("/about.html").as_deref(),
            Some("about.html")
        );
    }

    // 覆盖：越界、目录、点段、反斜杠、保留段与非根路径全部拒绝。
    #[test]
    fn rejects_traversal_reserved_and_directory_paths() {
        let rejected = [
            "/../secret.txt",
            "/assets/../secret.txt",
            "/%2e%2e/secret.txt",
            "/assets/",
            "/__cogxapi/inject.js",
            "/__cogxapi/secret.txt",
            "/sub/__cogxapi/x",
            "/a\\b",
            "/a//b",
            "/./index.html",
            "index.html",
        ];
        for value in rejected {
            assert!(
                decode_relative_path(value).is_none(),
                "should reject {value}"
            );
        }
    }
}
