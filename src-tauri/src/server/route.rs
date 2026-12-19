use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use axum::http::header::CONTENT_TYPE;
use axum::response::Response;
use cogx_core::contract::HostBootstrap;
use cogx_core::contract::PluginBootstrap;
use cogx_core::contract::PluginBootstrapInstance;
use cogx_core::contract::PluginMeta;
use cogx_core::contract::PluginTransportKind;
use cogx_core::file::is_file_within_root;
use cogx_core::identity::HOST_DOMAIN;
use cogx_core::identity::HostCapability;
use cogx_core::identity::Token;
use cogx_core::identity::TokenIdentity;
use cogx_core::identity::WindowKind;
use cogx_core::plugin::has_reserved_entry;
use percent_encoding::percent_decode_str;

use super::assets;
use super::auth::HostRoute;
use super::csp;
use super::inject;
use crate::state::ServerState;

/// `cogx.fetch` 本地读取的内部标记头：存在时跳过 HTML 注入，返回原始文件内容。
pub const RAW_FETCH_HEADER: &str = "x-cogx-raw";

/// 宿主域与插件域之外的所有请求都落到这里，按 Host 归属分派。
pub async fn fallback(State(state): State<Arc<ServerState>>, request: Request<Body>) -> Response {
    let route = match request.extensions().get::<HostRoute>() {
        Some(value) => value.clone(),
        None => return assets::status_response(StatusCode::BAD_REQUEST),
    };
    match route {
        HostRoute::Control
        | HostRoute::Dialog
        | HostRoute::WorkspaceHost { .. }
        | HostRoute::DockHost { .. }
        | HostRoute::PresetHost { .. } => handle_host_page(&state, &route, request).await,
        HostRoute::Plugin { domain, .. } => handle_plugin(&state, domain, request).await,
    }
}

// 宿主域静态资源：按域限制可访问 HTML 页面，顶层页面按窗口标签注入对应宿主窗口令牌。
async fn handle_host_page(
    state: &Arc<ServerState>,
    route: &HostRoute,
    request: Request<Body>,
) -> Response {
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
    if !host_page_allowed(route, &relative) {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    if !is_file_within_root(&state.host_root, &relative) {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    let head_only = request.method() == axum::http::Method::HEAD;
    // 脚本、样式、图片等静态资源不注入令牌，只有顶层宿主 HTML 页面才注入引导数据。
    if !relative.to_ascii_lowercase().ends_with(".html") {
        return serve_static(
            state,
            &state.host_root,
            &policy,
            "",
            request,
            head_only,
            false,
        )
        .await;
    }
    let query = request.uri().query().map(|value| value.to_string());
    let window_label = match resolve_host_window_label(route, &relative, query.as_deref()) {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::FORBIDDEN), &policy),
    };
    let (token, identity) = match state.host_window_identity(&window_label) {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::FORBIDDEN), &policy),
    };
    // 令牌身份必须与访问域匹配，不能拿其他域的窗口令牌注入。
    if !host_window_matches_route(route, &identity) {
        return with_policy(assets::status_response(StatusCode::FORBIDDEN), &policy);
    }
    let bootstrap = match build_host_bootstrap(state, token.as_str()) {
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
    serve_static(
        state,
        &state.host_root,
        &policy,
        &injection,
        request,
        head_only,
        false,
    )
    .await
}

// 宿主页面按域隔离：控制中心、dialog 浮窗、工作区域各自只服务自己的 HTML 页面，静态资源共用。
fn host_page_allowed(route: &HostRoute, relative: &str) -> bool {
    if !relative.to_ascii_lowercase().ends_with(".html") {
        return true;
    }
    match route {
        HostRoute::Control => relative == "control.html",
        HostRoute::Dialog => relative == "dialog.html",
        HostRoute::WorkspaceHost { .. } => relative == "workspace.html",
        HostRoute::DockHost { .. } => relative == "dock.html",
        HostRoute::PresetHost { .. } => relative == "presets.html",
        HostRoute::Plugin { .. } => false,
    }
}

// 解析当前请求对应的宿主窗口标签：控制中心与工作区支持缺省标签，dialog 浮窗必须显式携带。
fn resolve_host_window_label(
    route: &HostRoute,
    relative: &str,
    query: Option<&str>,
) -> Option<String> {
    let explicit = query_param(query, "window_label").filter(|value| !value.is_empty());
    match route {
        HostRoute::Control => Some(explicit.unwrap_or_else(|| "control".to_string())),
        HostRoute::Dialog => explicit,
        HostRoute::WorkspaceHost { workspace_id, .. } => {
            if let Some(label) = explicit {
                return Some(label);
            }
            if relative == "workspace.html" {
                return Some(cogx_core::address::workspace_label(workspace_id));
            }
            None
        }
        HostRoute::DockHost { workspace_id, .. } => {
            Some(explicit.unwrap_or_else(|| cogx_core::address::dock_window_label(workspace_id)))
        }
        HostRoute::PresetHost {
            preset_id,
            workspace_id,
            ..
        } => {
            Some(explicit.unwrap_or_else(|| {
                cogx_core::address::preset_window_label(workspace_id, preset_id)
            }))
        }
        HostRoute::Plugin { .. } => None,
    }
}

// 校验窗口令牌身份与访问域匹配：跨域标签不能借用其他窗口令牌。
fn host_window_matches_route(route: &HostRoute, identity: &TokenIdentity) -> bool {
    match route {
        HostRoute::Control => identity.window_kind == Some(WindowKind::Control),
        HostRoute::Dialog => {
            matches!(
                identity.window_kind,
                Some(WindowKind::DialogNotify | WindowKind::DialogConfirm)
            ) && identity.workspace_id.is_none()
        }
        HostRoute::WorkspaceHost { workspace_id, .. } => {
            identity.window_kind == Some(WindowKind::Workspace)
                && identity.workspace_id.as_ref() == Some(workspace_id)
        }
        HostRoute::DockHost { workspace_id, .. } => {
            identity.window_kind == Some(WindowKind::Dock)
                && identity.workspace_id.as_ref() == Some(workspace_id)
                && identity.capability == Some(HostCapability::Dock)
        }
        HostRoute::PresetHost {
            preset_id,
            workspace_id,
            ..
        } => {
            identity.window_kind == Some(WindowKind::Presets)
                && identity.workspace_id.as_ref() == Some(workspace_id)
                && identity.capability == Some(HostCapability::Preset(preset_id.clone()))
        }
        HostRoute::Plugin { .. } => false,
    }
}

// 从查询串读取指定参数并做 URL 百分号解码；不存在或解码失败返回 None。
fn query_param(query: Option<&str>, wanted: &str) -> Option<String> {
    let query = query?;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_key, raw_value) = match pair.split_once('=') {
            Some((key, value)) => (key, value),
            None => (pair, ""),
        };
        let key = match percent_decode_str(raw_key).decode_utf8() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if key != wanted {
            continue;
        }
        let value = match percent_decode_str(raw_value).decode_utf8() {
            Ok(value) => value,
            Err(_) => return None,
        };
        return Some(value.into_owned());
    }
    None
}

// 插件域资源：先按 Host 确认实例与插件目录，再放行注入脚本或静态资源。
async fn handle_plugin(
    state: &Arc<ServerState>,
    domain: String,
    request: Request<Body>,
) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();

    // Host 唯一确定实例：按域一次取出令牌与身份快照，再取对应插件目录与元数据。
    let found = {
        let tokens = match state.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        tokens.find_by_domain(&domain)
    };
    let Some((token, instance)) = found else {
        return assets::status_response(StatusCode::NOT_FOUND);
    };
    let Some(workspace_id) = instance.workspace_id.clone() else {
        return assets::status_response(StatusCode::NOT_FOUND);
    };
    let Some(plugin_id) = instance.plugin_id() else {
        return assets::status_response(StatusCode::NOT_FOUND);
    };
    let policy = csp::plugin_csp(state.port, workspace_id.as_str());
    let asset = {
        let assets = match state.plugin_assets.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        assets.get(&domain).cloned()
    };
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
    if path == "/__cogxapi/inject.js" {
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
    // cogx.fetch 本地读取带内部标记头：跳过引导数据注入，返回原始文件内容。
    let raw_fetch = request.headers().get(RAW_FETCH_HEADER).is_some();
    let injection = if raw_fetch {
        String::new()
    } else {
        let bootstrap = match build_plugin_bootstrap_json(
            state.port,
            &token,
            &instance,
            &asset.meta,
            PluginTransportKind::Ws,
            None,
        ) {
            Ok(value) => value,
            Err(error) => {
                let message = error.to_string();
                state.logger.log_system(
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
        inject::build_plugin_injection(&bootstrap)
    };
    let head_only = method == axum::http::Method::HEAD;
    // 开启自动重载的插件统一 no-store，并忽略条件请求，保证保存后刷新拿到新资源。
    let auto_reload = plugin_auto_reload(state, &workspace_id, &plugin_id);
    serve_static(
        state,
        &plugin_dir,
        &policy,
        &injection,
        request,
        head_only,
        auto_reload,
    )
    .await
}

// 判断插件是否开启了源码变化自动重载。
fn plugin_auto_reload(
    state: &ServerState,
    workspace_id: &cogx_core::contract::WorkspaceId,
    plugin_id: &cogx_core::contract::PluginId,
) -> bool {
    let runtime = {
        let workspaces = match state.workspaces.read() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        workspaces.get(workspace_id).cloned()
    };
    match runtime {
        Some(runtime) => runtime.entry_auto_reload(plugin_id),
        None => false,
    }
}

// 公共静态资源出口：根路径改写为 index.html，交给 ServeDir 并按策略完成注入与响应头处理。
async fn serve_static(
    state: &ServerState,
    base_dir: &std::path::Path,
    policy: &str,
    injection: &str,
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
    let response = assets::serve_dir(base_dir, request).await;
    assets::finalize_response(
        response,
        &state.logger,
        policy,
        injection,
        head_only,
        no_store,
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

// 插件页引导数据：令牌、传输方式、WS 地址（仅 WS 形态）、实例快照与 meta（wire 字段全部 snake_case）。
pub(crate) fn build_plugin_bootstrap_json(
    port: u16,
    token: &Token,
    instance: &TokenIdentity,
    meta: &PluginMeta,
    transport: PluginTransportKind,
    weblet_body: Option<String>,
) -> anyhow::Result<String> {
    let ws_url = match transport {
        PluginTransportKind::Ws => Some(format!("ws://{HOST_DOMAIN}:{port}/__cogxapi/ws")),
        PluginTransportKind::Ipc => None,
    };
    let Some(workspace_id) = instance.workspace_id.clone() else {
        return Err(anyhow::anyhow!("plugin bootstrap missing workspace id"));
    };
    let Some(plugin_id) = instance.plugin_id() else {
        return Err(anyhow::anyhow!("plugin bootstrap missing plugin id"));
    };
    // 插件标识已包含来源与插件名，拆出来填实例快照，避免再判一次 Option。
    let source = plugin_id.source()?;
    let plugin_name = plugin_id.plugin_name()?;
    let mode = instance.plugin_mode.unwrap_or_default();
    let bootstrap = PluginBootstrap {
        role: "plugin".to_string(),
        transport,
        token: token.as_str().to_string(),
        ws_url,
        instance: PluginBootstrapInstance {
            workspace_id,
            plugin_id,
            source,
            plugin_name,
            mode,
        },
        meta: meta.clone(),
        weblet_body,
    };
    Ok(serde_json::to_string(&bootstrap)?)
}

// 宿主页引导数据：注入当前窗口令牌与 WS 地址。
fn build_host_bootstrap(state: &ServerState, token: &str) -> anyhow::Result<String> {
    let ws_url = format!("ws://{HOST_DOMAIN}:{}/__cogxapi/ws", state.port);
    let bootstrap = HostBootstrap {
        role: "host".to_string(),
        token: token.to_string(),
        ws_url,
    };
    Ok(serde_json::to_string(&bootstrap)?)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::host_page_allowed;
    use super::host_window_matches_route;
    use super::query_param;
    use super::replace_path;
    use super::resolve_host_window_label;
    use super::with_policy;
    use crate::server::auth::HostRoute;
    use axum::body::Body;
    use axum::http::Request;
    use axum::response::Response;
    use cogx_core::contract::WorkspaceId;
    use cogx_core::identity::TokenIdentity;
    use cogx_core::identity::WindowKind;

    // 覆盖：宿主页面按域隔离，静态资源各域共用，dialog 域只服务 dialog.html。
    #[test]
    fn host_page_allowed_isolates_pages_per_domain() -> anyhow::Result<()> {
        assert!(host_page_allowed(&HostRoute::Control, "control.html"));
        assert!(!host_page_allowed(&HostRoute::Control, "workspace.html"));
        assert!(host_page_allowed(&HostRoute::Dialog, "dialog.html"));
        assert!(!host_page_allowed(&HostRoute::Dialog, "control.html"));
        let workspace_route = HostRoute::WorkspaceHost {
            workspace_id: WorkspaceId::parse("w-00")?,
            domain: "w-00.localhost".to_string(),
        };
        assert!(host_page_allowed(&workspace_route, "workspace.html"));
        assert!(!host_page_allowed(&workspace_route, "presets.html"));
        assert!(!host_page_allowed(&workspace_route, "control.html"));
        assert!(host_page_allowed(&HostRoute::Control, "assets/app.js"));
        let dock_route = HostRoute::DockHost {
            workspace_id: WorkspaceId::parse("w-00")?,
            domain: "dock.w-00.localhost".to_string(),
        };
        assert!(host_page_allowed(&dock_route, "dock.html"));
        assert!(!host_page_allowed(&dock_route, "workspace.html"));
        let preset_route = HostRoute::PresetHost {
            preset_id: cogx_core::contract::PresetId::parse("p-00")?,
            workspace_id: WorkspaceId::parse("w-00")?,
            domain: "p-00.w-00.localhost".to_string(),
        };
        assert!(host_page_allowed(&preset_route, "presets.html"));
        assert!(!host_page_allowed(&preset_route, "dock.html"));
        Ok(())
    }

    // 覆盖：窗口标签解析支持控制中心与工作区缺省值，dialog 必须显式携带，查询参数会解码。
    #[test]
    fn resolves_window_label_by_domain_and_query() -> anyhow::Result<()> {
        let workspace_id = WorkspaceId::parse("w-00")?;
        let workspace_route = HostRoute::WorkspaceHost {
            workspace_id: workspace_id.clone(),
            domain: "w-00.localhost".to_string(),
        };
        assert_eq!(
            resolve_host_window_label(&HostRoute::Control, "control.html", None).as_deref(),
            Some("control")
        );
        assert_eq!(
            resolve_host_window_label(&workspace_route, "workspace.html", None).as_deref(),
            Some("workspace-w-00")
        );
        assert_eq!(
            resolve_host_window_label(&workspace_route, "presets.html", None),
            None
        );
        let dock_route = HostRoute::DockHost {
            workspace_id: workspace_id.clone(),
            domain: "dock.w-00.localhost".to_string(),
        };
        assert_eq!(
            resolve_host_window_label(&dock_route, "dock.html", None).as_deref(),
            Some("dock-w-00")
        );
        let preset_route = HostRoute::PresetHost {
            preset_id: cogx_core::contract::PresetId::parse("p-00")?,
            workspace_id,
            domain: "p-00.w-00.localhost".to_string(),
        };
        assert_eq!(
            resolve_host_window_label(&preset_route, "presets.html", None).as_deref(),
            Some("preset-w-00-p-00")
        );
        assert_eq!(
            resolve_host_window_label(&HostRoute::Dialog, "dialog.html", None),
            None
        );
        assert_eq!(
            resolve_host_window_label(
                &HostRoute::Dialog,
                "dialog.html",
                Some("type=notify&window_label=notify-n-1")
            )
            .as_deref(),
            Some("notify-n-1")
        );
        assert_eq!(
            query_param(Some("a=1&label=workspace%2Dw%2D00"), "label").as_deref(),
            Some("workspace-w-00")
        );
        assert_eq!(query_param(None, "label"), None);
        assert_eq!(
            query_param(Some("flag&label="), "label").as_deref(),
            Some("")
        );
        Ok(())
    }

    // 覆盖：窗口令牌身份必须与访问域匹配，跨域标签不能借用其他窗口令牌。
    #[test]
    fn rejects_cross_domain_window_tokens() -> anyhow::Result<()> {
        let workspace_id = WorkspaceId::parse("w-00")?;
        let workspace_route = HostRoute::WorkspaceHost {
            workspace_id: workspace_id.clone(),
            domain: "w-00.localhost".to_string(),
        };
        let other_workspace_route = HostRoute::WorkspaceHost {
            workspace_id: WorkspaceId::parse("w-01")?,
            domain: "w-01.localhost".to_string(),
        };
        let control = TokenIdentity::control("control".to_string());
        let workspace = TokenIdentity::host_window(
            "workspace-w-00".to_string(),
            WindowKind::Workspace,
            Some(workspace_id),
            None,
        );
        let notify = TokenIdentity::host_window(
            "notify-n-1".to_string(),
            WindowKind::DialogNotify,
            None,
            Some("n-1".to_string()),
        );
        assert!(host_window_matches_route(&HostRoute::Control, &control));
        assert!(!host_window_matches_route(&HostRoute::Dialog, &control));
        assert!(host_window_matches_route(&workspace_route, &workspace));
        assert!(!host_window_matches_route(
            &other_workspace_route,
            &workspace
        ));
        assert!(!host_window_matches_route(&HostRoute::Control, &workspace));
        assert!(host_window_matches_route(&HostRoute::Dialog, &notify));
        assert!(!host_window_matches_route(&workspace_route, &notify));
        Ok(())
    }

    // 覆盖：根路径重写为 index.html 并丢弃原查询串。
    #[test]
    fn replace_path_rewrites_request_uri() -> anyhow::Result<()> {
        let mut request = Request::builder().uri("/?from=test").body(Body::empty())?;
        replace_path(&mut request, "/index.html");
        assert_eq!(request.uri().path(), "/index.html");
        Ok(())
    }

    // 覆盖：附加 CSP 头时保留原响应状态码。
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
