use std::fs;
use std::path::Path;

use axum::body::Body;
use axum::http::header::CONTENT_LENGTH;
use axum::http::header::CONTENT_TYPE;
use axum::http::Request;
use axum::http::StatusCode;
use axum::response::Response;
use cogx_core::plugin::RESERVED_API_SEGMENT;
use percent_encoding::percent_decode_str;
use tower::ServiceExt;
use tower_http::services::ServeDir;

/// `cogx.fetch` 本地读取使用的内部标记：带此标记的请求跳过 HTML 注入。
pub const RAW_FETCH_HEADER: &str = "x-cogx-raw";

/// 解码并校验请求路径，返回资源根内的相对路径；不合法返回 None。
///
/// 规则：拒绝 `..`、`.`、空段、反斜杠、NUL 与保留段 `__cogxapi`；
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
        if segment.is_empty() || segment == "." || segment == ".." {
            return None;
        }
        if segment == RESERVED_API_SEGMENT {
            return None;
        }
    }
    Some(trimmed.to_string())
}

/// 规范化后判断目标是否是允许根内的普通文件，拦住 `..`、目录与符号链接逃逸。
pub fn check_file_inside(base_dir: &Path, relative: &str) -> bool {
    let base = match fs::canonicalize(base_dir) {
        Ok(value) => value,
        Err(_) => return false,
    };
    let target = base.join(relative);
    let resolved = match fs::canonicalize(&target) {
        Ok(value) => value,
        Err(_) => return false,
    };
    if !resolved.starts_with(&base) {
        return false;
    }
    match fs::metadata(&resolved) {
        Ok(metadata) => metadata.is_file(),
        Err(_) => false,
    }
}

/// 交给 tower-http 的 `ServeDir` 端出静态资源，自动处理 Content-Type、ETag、Range 与 304。
pub async fn serve_dir(base_dir: &Path, request: Request<Body>) -> Response {
    let service = ServeDir::new(base_dir).append_index_html_on_directories(false);
    let result = service.oneshot(request).await;
    let response = match result {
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

/// 处理静态响应：附 CSP；HTML 导航用 lol-html 注入，原始读取与静态资源原样透传。
pub async fn finalize_response(
    response: Response,
    policy: &str,
    injection: Option<&str>,
    raw_fetch: bool,
    head_only: bool,
) -> Response {
    let (mut parts, body) = response.into_parts();
    let content_type = match parts.headers.get(CONTENT_TYPE).and_then(|value| value.to_str().ok())
    {
        Some(value) => value.to_ascii_lowercase(),
        None => String::new(),
    };
    let is_html = content_type.starts_with("text/html");
    if let Ok(value) = axum::http::HeaderValue::from_str(policy) {
        parts
            .headers
            .insert("content-security-policy", value);
    }
    let should_inject = is_html
        && !raw_fetch
        && !head_only
        && parts.status == StatusCode::OK
        && injection.is_some();
    if should_inject {
        let injection_html = injection.unwrap_or_default();
        let bytes = match axum::body::to_bytes(body, MAX_HTML_BYTES).await {
            Ok(value) => value,
            Err(_) => return status_response(StatusCode::INTERNAL_SERVER_ERROR),
        };
        let rewritten = match super::inject::inject_html(&bytes, injection_html) {
            Ok(value) => value,
            Err(_) => return status_response(StatusCode::INTERNAL_SERVER_ERROR),
        };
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
    if is_html && !raw_fetch {
        parts.headers.insert(
            axum::http::header::CACHE_CONTROL,
            axum::http::HeaderValue::from_static("no-store"),
        );
        parts.headers.insert(
            axum::http::header::REFERRER_POLICY,
            axum::http::HeaderValue::from_static("no-referrer"),
        );
    }
    Response::from_parts(parts, body)
}

const MAX_HTML_BYTES: usize = 64 * 1024 * 1024;

#[cfg(test)]
mod tests {
    use super::check_file_inside;
    use super::decode_relative_path;
    use std::fs;
    use std::time::SystemTime;
    use std::time::UNIX_EPOCH;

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

    #[test]
    fn check_file_inside_blocks_symlink_escape_and_directories() -> anyhow::Result<()> {
        let nanos = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(duration) => duration.as_nanos(),
            Err(_) => 0,
        };
        let root = std::env::temp_dir().join(format!("cogx-assets-{}-{nanos}", std::process::id()));
        let base = root.join("base");
        fs::create_dir_all(&base)?;
        fs::write(base.join("ok.txt"), "ok")?;
        fs::create_dir_all(base.join("dir"))?;
        let outside = root.join("outside.txt");
        fs::write(&outside, "secret")?;
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, base.join("escape.txt"))?;
        }

        assert!(check_file_inside(&base, "ok.txt"));
        assert!(!check_file_inside(&base, "dir"));
        assert!(!check_file_inside(&base, "missing.txt"));
        assert!(!check_file_inside(&base, "../outside.txt"));
        #[cfg(unix)]
        assert!(!check_file_inside(&base, "escape.txt"));

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
