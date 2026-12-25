//! Host 校验中间件：提取 Host 头并套用核心层域名解析规则，把路由写入请求扩展。

use std::sync::Arc;

use axum::extract::Request;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::HOST;
use axum::middleware::Next;
use axum::response::IntoResponse;
use axum::response::Response;
use cogx_core::host_route::parse_host;

use crate::state::ServerState;
pub use cogx_core::host_route::HostRoute;

/// 所有请求先过 Host 校验；不合法一律 400，通过后把路由写入请求扩展。
///
/// 解析规则在核心层 `cogx_core::host_route`，这里只负责从请求头取值与构造响应。
pub async fn host_guard(
    State(state): State<Arc<ServerState>>,
    mut request: Request,
    next: Next,
) -> Response {
    let host_value = match request.headers().get(HOST) {
        Some(value) => match value.to_str() {
            Ok(text) => text.to_string(),
            Err(_) => {
                state.logger().log_system(
                    "warn",
                    None,
                    None,
                    "http.host",
                    "INVALID_HOST_ENCODING",
                    None,
                );
                return (StatusCode::BAD_REQUEST, "invalid host header").into_response();
            }
        },
        None => {
            state
                .logger()
                .log_system("warn", None, None, "http.host", "MISSING_HOST", None);
            return (StatusCode::BAD_REQUEST, "missing host header").into_response();
        }
    };
    let route = match parse_host(&host_value, state.port) {
        Some(value) => value,
        None => {
            state
                .logger()
                .log_system("warn", None, None, "http.host", "INVALID_HOST", None);
            return (StatusCode::BAD_REQUEST, "invalid host").into_response();
        }
    };
    request.extensions_mut().insert(route);
    next.run(request).await
}
