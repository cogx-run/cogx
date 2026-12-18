use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::header::CACHE_CONTROL;
use axum::http::header::CONTENT_TYPE;
use axum::http::Request;
use axum::http::StatusCode;
use axum::response::Response;
use cogx_core::file::is_file_within_root;
use cogx_core::identity::HOST_DOMAIN;
use cogx_core::plugin::has_reserved_entry;
use cogx_core::RunningInstance;
use serde_json::json;

use super::assets;
use super::auth::HostRoute;
use super::csp;
use super::inject;
use crate::state::ServerState;

/// 宿主域与插件域之外的所有请求都落到这里，按 Host 归属分派。
pub async fn fallback(State(state): State<Arc<ServerState>>, request: Request<Body>) -> Response {
    let route = match request.extensions().get::<HostRoute>() {
        Some(value) => value.clone(),
        None => return assets::status_response(StatusCode::BAD_REQUEST),
    };
    match route {
        HostRoute::Host => handle_host(&state, request).await,
        HostRoute::Plugin { domain, .. } => handle_plugin(&state, domain, request).await,
    }
}

// 宿主域静态资源：只放行文件，HTML 注入宿主令牌引导数据（不注入插件脚本）。
async fn handle_host(state: &Arc<ServerState>, request: Request<Body>) -> Response {
    let policy = csp::host_csp(state.port);
    let path = request.uri().path().to_string();
    // 宿主域只开放 /__cogxapi/ws（独立路由）；其余保留路径一律 404。
    if path == "/__cogxapi" || path.starts_with("/__cogxapi/") {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    let relative = match assets::decode_relative_path(&path) {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy),
    };
    if !is_file_within_root(&state.host_root, &relative) {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    let bootstrap = match build_host_bootstrap(state) {
        Ok(value) => value,
        Err(error) => {
            let message = error.to_string();
            state.logger.log_system(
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
    let injection = inject::build_host_injection(&bootstrap);
    let raw_fetch = request.headers().contains_key(assets::RAW_FETCH_HEADER);
    let head_only = request.method() == axum::http::Method::HEAD;
    let mut request = request;
    if request.uri().path() == "/" {
        replace_path(&mut request, "/index.html");
    }
    let response = assets::serve_dir(&state.host_root, request).await;
    assets::finalize_response(
        response,
        &state.logger,
        &policy,
        Some(&injection),
        raw_fetch,
        head_only,
    )
    .await
}

// 插件域资源：先按 Host 确认实例与插件目录，再放行注入脚本或静态资源。
async fn handle_plugin(state: &Arc<ServerState>, domain: String, request: Request<Body>) -> Response {
    let policy = csp::plugin_csp(state.port);
    let method = request.method().clone();
    let path = request.uri().path().to_string();

    // Host 唯一确定实例：按域查运行实例，再取对应插件目录。
    let instance = {
        let instances = match state.instances.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        instances.lookup_by_domain(&domain).cloned()
    };
    let instance = match instance {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy),
    };
    let plugin_dir = {
        let dirs = match state.plugin_dirs.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        dirs.get(&domain).cloned()
    };
    let plugin_dir = match plugin_dir {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy),
    };
    // 防御：扫描阶段已拒绝，这里再挡一次目录内出现保留项的情况。
    if has_reserved_entry(&plugin_dir) {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }

    // 唯一的插件域保留路径：注入脚本本身；未登记或已过期实例不发放。
    if path == "/__cogxapi/inject.js" {
        if method != axum::http::Method::GET && method != axum::http::Method::HEAD {
            return with_policy(assets::status_response(StatusCode::METHOD_NOT_ALLOWED), &policy);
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
    // 插件目录里的 __cogxapi 不参与路由。
    if path == "/__cogxapi" || path.starts_with("/__cogxapi/") {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }

    let relative = match assets::decode_relative_path(&path) {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy),
    };
    if !is_file_within_root(&plugin_dir, &relative) {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    let bootstrap = match build_plugin_bootstrap(state, &instance) {
        Ok(value) => value,
        Err(error) => {
            let message = error.to_string();
            state.logger.log_system(
                "error",
                Some(&instance.workspace_id),
                Some(&instance.plugin_id),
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
    let injection = inject::build_plugin_injection(&bootstrap);
    let raw_fetch = request.headers().contains_key(assets::RAW_FETCH_HEADER);
    let head_only = method == axum::http::Method::HEAD;
    let mut request = request;
    if request.uri().path() == "/" {
        replace_path(&mut request, "/index.html");
    }
    let response = assets::serve_dir(&plugin_dir, request).await;
    assets::finalize_response(
        response,
        &state.logger,
        &policy,
        Some(&injection),
        raw_fetch,
        head_only,
    )
    .await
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

// 插件页引导数据：令牌、WS 地址与实例快照（wire 字段全部 snake_case）。
fn build_plugin_bootstrap(
    state: &ServerState,
    instance: &RunningInstance,
) -> anyhow::Result<String> {
    let ws_url = format!("ws://{HOST_DOMAIN}:{}/__cogxapi/ws", state.port);
    let domain = cogx_core::plugin_domain(
        &instance.plugin_name,
        &instance.source,
        &instance.workspace_id,
    );
    let meta = {
        let metas = match state.plugin_metas.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        metas.get(&domain).cloned()
    }
    .unwrap_or_else(|| {
        cogx_core::plugin::meta::parse_index_meta(&instance.plugin_name, b"")
    });
    let bootstrap = json!({
        "role": "plugin",
        "token": instance.token.as_str(),
        "ws_url": ws_url,
        "instance": {
            "workspace_id": instance.workspace_id.as_str(),
            "plugin_id": instance.plugin_id.as_str(),
            "source": instance.source.as_str(),
            "plugin_name": instance.plugin_name.as_str(),
            "mode": instance.mode,
        },
        "meta": meta,
    });
    Ok(serde_json::to_string(&bootstrap)?)
}

// 宿主页引导数据：只注入宿主令牌与 WS 地址。
fn build_host_bootstrap(state: &ServerState) -> anyhow::Result<String> {
    let ws_url = format!("ws://{HOST_DOMAIN}:{}/__cogxapi/ws", state.port);
    let bootstrap = json!({
        "role": "host",
        "token": state.host_token().as_str(),
        "ws_url": ws_url,
    });
    Ok(serde_json::to_string(&bootstrap)?)
}

#[cfg(test)]
mod tests {
    use super::replace_path;
    use super::with_policy;
    use axum::body::Body;
    use axum::http::Request;
    use axum::response::Response;

    #[test]
    fn replace_path_rewrites_request_uri() -> anyhow::Result<()> {
        let mut request = Request::builder().uri("/?from=test").body(Body::empty())?;
        replace_path(&mut request, "/index.html");
        assert_eq!(request.uri().path(), "/index.html");
        Ok(())
    }

    #[test]
    fn with_policy_sets_csp_header_and_keeps_status() {
        let mut response = Response::new(Body::empty());
        *response.status_mut() = axum::http::StatusCode::NOT_FOUND;
        let response = with_policy(response, "default-src 'self'");
        assert_eq!(response.status(), axum::http::StatusCode::NOT_FOUND);
        assert_eq!(
            response
                .headers()
                .get("content-security-policy")
                .and_then(|value| value.to_str().ok()),
            Some("default-src 'self'")
        );
    }
}
