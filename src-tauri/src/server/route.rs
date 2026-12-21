use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use axum::http::header::CONTENT_TYPE;
use axum::response::Response;
use cogx_core::contract::PluginTransportKind;
use cogx_core::contract::PresetId;
use cogx_core::contract::WorkspaceId;
use cogx_core::file::is_file_within_root;
use cogx_core::identity::HostCapability;
use cogx_core::identity::TokenIdentity;
use cogx_core::identity::WindowKind;
use cogx_core::plugin::has_reserved_entry;
use percent_encoding::percent_decode_str;

use super::assets;
use super::auth::HostRoute;
use crate::state::ServerState;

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
        HostRoute::Plugin { domain, .. } => handle_plugin(&state, domain, request).await,
    }
}

/// 宿主页面类型：全部 5 个入口都从同一个宿主域按路径提供。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HostPage {
    Control,
    Workspace,
    Dock,
    Presets,
    Dialog,
}

/// 解析后的宿主页面目标：令牌标签与工作区/预设定位参数。
#[derive(Debug, Clone, PartialEq, Eq)]
struct HostPageTarget {
    page: HostPage,
    window_label: String,
    workspace_id: Option<WorkspaceId>,
    preset_id: Option<PresetId>,
}

// 宿主域静态资源：所有页面共用宿主根，HTML 只放行 5 个入口，并按窗口令牌校验页面归属。
async fn handle_host_page(state: &Arc<ServerState>, request: Request<Body>) -> Response {
    let policy = cogx_core::csp::host_csp(state.port);
    let path = request.uri().path().to_string();
    // 宿主域只开放 /__cogxapi/ws 与上传路由（独立路由）；其余保留路径一律 404。
    if path == "/__cogxapi" || path.starts_with("/__cogxapi/") {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    let relative = match cogx_core::file::decode_static_path(&path) {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy),
    };
    if !host_page_allowed(&relative) {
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
    let target = match resolve_host_page_target(&relative, query.as_deref()) {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::FORBIDDEN), &policy),
    };
    let (token, identity) = match state.host_window_identity(&target.window_label) {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::FORBIDDEN), &policy),
    };
    // 令牌身份必须与请求页面及定位参数匹配，不能拿其他窗口或别的工作区令牌注入。
    if !host_window_matches_page(&target, &identity) {
        return with_policy(assets::status_response(StatusCode::FORBIDDEN), &policy);
    }
    let bootstrap = match cogx_core::contract::host_bootstrap_json(
        state.port,
        token.as_str(),
        state.current_language(),
    ) {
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
    let injection = cogx_core::html_inject::build_host_injection(&bootstrap);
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

// 宿主域 HTML 白名单：5 个页面入口，其余非 HTML 资源共用；旧子域与未知页面一律 404。
fn host_page_allowed(relative: &str) -> bool {
    if !relative.to_ascii_lowercase().ends_with(".html") {
        return true;
    }
    matches!(
        host_page_from_path(relative),
        Some(
            HostPage::Control
                | HostPage::Workspace
                | HostPage::Dock
                | HostPage::Presets
                | HostPage::Dialog
        )
    )
}

// 按路径识别 5 个宿主页面入口。
pub(crate) fn host_page_from_path(relative: &str) -> Option<HostPage> {
    match relative {
        "control.html" => Some(HostPage::Control),
        "workspace.html" => Some(HostPage::Workspace),
        "dock.html" => Some(HostPage::Dock),
        "presets.html" => Some(HostPage::Presets),
        "dialog.html" => Some(HostPage::Dialog),
        _ => None,
    }
}

// 解析宿主页面目标：控制中心固定窗口标签；工作区/程序坞/预设由查询参数推导；dialog 必须显式携带。
fn resolve_host_page_target(relative: &str, query: Option<&str>) -> Option<HostPageTarget> {
    let page = host_page_from_path(relative)?;
    match page {
        HostPage::Control => Some(HostPageTarget {
            page,
            window_label: "control".to_string(),
            workspace_id: None,
            preset_id: None,
        }),
        HostPage::Workspace => {
            let workspace_text = query_param(query, "workspace")?;
            let workspace_id = WorkspaceId::parse(&workspace_text).ok()?;
            let window_label = cogx_core::address::workspace_label(&workspace_id);
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: Some(workspace_id),
                preset_id: None,
            })
        }
        HostPage::Dock => {
            let workspace_text = query_param(query, "workspace")?;
            let workspace_id = WorkspaceId::parse(&workspace_text).ok()?;
            let window_label = cogx_core::address::dock_window_label(&workspace_id);
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: Some(workspace_id),
                preset_id: None,
            })
        }
        HostPage::Presets => {
            let workspace_text = query_param(query, "workspace")?;
            let preset_text = query_param(query, "preset")?;
            let workspace_id = WorkspaceId::parse(&workspace_text).ok()?;
            let preset_id = PresetId::parse(&preset_text).ok()?;
            let window_label = cogx_core::address::preset_window_label(&workspace_id, &preset_id);
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: Some(workspace_id),
                preset_id: Some(preset_id),
            })
        }
        HostPage::Dialog => {
            let window_label =
                query_param(query, "window_label").filter(|value| !value.is_empty())?;
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: None,
                preset_id: None,
            })
        }
    }
}

// 校验窗口令牌身份与宿主页面归属：页面类型、工作区、预设与标签必须匹配。
fn host_window_matches_page(target: &HostPageTarget, identity: &TokenIdentity) -> bool {
    match target.page {
        HostPage::Control => identity.window_kind == Some(WindowKind::Control),
        HostPage::Workspace => {
            identity.window_kind == Some(WindowKind::Workspace)
                && identity.workspace_id == target.workspace_id
        }
        HostPage::Dock => {
            identity.window_kind == Some(WindowKind::Dock)
                && identity.workspace_id == target.workspace_id
                && identity.capability == Some(HostCapability::Dock)
        }
        HostPage::Presets => {
            identity.window_kind == Some(WindowKind::Presets)
                && identity.workspace_id == target.workspace_id
                && match target.preset_id.clone() {
                    Some(preset_id) => {
                        identity.capability == Some(HostCapability::Preset(preset_id))
                    }
                    None => false,
                }
        }
        HostPage::Dialog => {
            matches!(
                identity.window_kind,
                Some(
                    WindowKind::DialogNotify
                        | WindowKind::DialogConfirm
                        | WindowKind::DialogFault
                        | WindowKind::DialogAuth
                )
            ) && identity.window_label.as_deref() == Some(target.window_label.as_str())
        }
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

// 插件域资源：先按 Host 确认运行实例与插件目录，再放行注入脚本或静态资源。
// 静态资源线路按设计不逐请求校验令牌，以域与运行实例为边界。
async fn handle_plugin(
    state: &Arc<ServerState>,
    domain: String,
    request: Request<Body>,
) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();

    // Host 唯一确定实例：按域一次取出令牌与身份快照，再取对应插件目录与元数据。
    let found = {
        let tokens = state
            .tokens
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
    let policy = cogx_core::csp::plugin_csp(state.port);
    let asset = {
        let assets = state
            .plugin_assets
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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

    let relative = match cogx_core::file::decode_static_path(&path) {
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
        let config = state.effective_plugin_config(&workspace_id, &plugin_id, &asset.meta.config);
        let bootstrap = match cogx_core::contract::plugin_bootstrap_json(
            state.port,
            &token,
            &instance,
            &asset.meta,
            PluginTransportKind::Ws,
            state.current_language(),
            config,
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
        cogx_core::html_inject::build_plugin_injection(&bootstrap)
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
        let workspaces = state
            .workspaces
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::HostPage;
    use super::host_page_allowed;
    use super::host_window_matches_page;
    use super::query_param;
    use super::replace_path;
    use super::resolve_host_page_target;
    use super::with_policy;
    use axum::body::Body;
    use axum::http::Request;
    use axum::response::Response;
    use cogx_core::contract::PresetId;
    use cogx_core::contract::WorkspaceId;
    use cogx_core::identity::HostCapability;
    use cogx_core::identity::TokenIdentity;
    use cogx_core::identity::WindowKind;

    // 覆盖：宿主 HTML 只放行 5 个入口，非 HTML 资源全部放行，未知页面拒绝。
    #[test]
    fn host_page_whitelist_allows_five_entries_and_assets() {
        for page in [
            "control.html",
            "workspace.html",
            "dock.html",
            "presets.html",
            "dialog.html",
            "assets/app.js",
            "nested/style.css",
        ] {
            assert!(host_page_allowed(page), "should allow {page}");
        }
        assert!(!host_page_allowed("index.html"));
        assert!(!host_page_allowed("other.html"));
    }

    // 覆盖：页面目标按查询参数推导令牌标签与工作区/预设定位。
    #[test]
    fn resolves_host_page_targets() -> anyhow::Result<()> {
        let workspace_id = WorkspaceId::parse("w-00")?;
        let preset_id = PresetId::parse("p-00")?;
        assert_eq!(
            resolve_host_page_target("control.html", None).map(|target| target.window_label),
            Some("control".to_string())
        );
        let workspace = resolve_host_page_target("workspace.html", Some("workspace=w-00"))
            .ok_or_else(|| anyhow::anyhow!("missing workspace target"))?;
        assert_eq!(workspace.page, HostPage::Workspace);
        assert_eq!(workspace.window_label, "workspace-w-00");
        assert_eq!(workspace.workspace_id, Some(workspace_id.clone()));
        let dock = resolve_host_page_target("dock.html", Some("workspace=w-00"))
            .ok_or_else(|| anyhow::anyhow!("missing dock target"))?;
        assert_eq!(dock.window_label, "dock-w-00");
        let presets = resolve_host_page_target("presets.html", Some("workspace=w-00&preset=p-00"))
            .ok_or_else(|| anyhow::anyhow!("missing presets target"))?;
        assert_eq!(presets.window_label, "preset-w-00-p-00");
        assert_eq!(presets.preset_id, Some(preset_id));
        assert_eq!(
            resolve_host_page_target("workspace.html", Some("window_label=workspace-w-00")),
            None
        );
        assert_eq!(resolve_host_page_target("dialog.html", None), None);
        assert_eq!(
            resolve_host_page_target("dialog.html", Some("window_label=notify-n-1"))
                .map(|target| target.window_label),
            Some("notify-n-1".to_string())
        );
        Ok(())
    }

    // 覆盖：窗口令牌身份必须与页面类型、工作区、预设和标签匹配。
    #[test]
    fn checks_window_tokens_against_host_pages() -> anyhow::Result<()> {
        let workspace_id = WorkspaceId::parse("w-00")?;
        let preset_id = PresetId::parse("p-00")?;
        let control = TokenIdentity::control("control".to_string());
        let workspace = TokenIdentity::host_window(
            "workspace-w-00".to_string(),
            WindowKind::Workspace,
            Some(workspace_id.clone()),
            None,
        );
        let dock = TokenIdentity::host_capability(
            HostCapability::Dock,
            WindowKind::Dock,
            Some("dock-w-00".to_string()),
            workspace_id.clone(),
            false,
        );
        let preset = TokenIdentity::host_capability(
            HostCapability::Preset(preset_id),
            WindowKind::Presets,
            Some("preset-w-00-p-00".to_string()),
            workspace_id,
            false,
        );
        let notify = TokenIdentity::host_window(
            "notify-n-1".to_string(),
            WindowKind::DialogNotify,
            None,
            Some("n-1".to_string()),
        );
        let auth = TokenIdentity::host_window(
            "auth-w-00-local-pet".to_string(),
            WindowKind::DialogAuth,
            Some(WorkspaceId::parse("w-00")?),
            Some("local.pet".to_string()),
        );
        let control_target = resolve_host_page_target("control.html", None)
            .ok_or_else(|| anyhow::anyhow!("missing control target"))?;
        assert!(host_window_matches_page(&control_target, &control));
        assert!(!host_window_matches_page(&control_target, &workspace));

        let workspace_target = resolve_host_page_target("workspace.html", Some("workspace=w-00"))
            .ok_or_else(|| anyhow::anyhow!("missing workspace target"))?;
        assert!(host_window_matches_page(&workspace_target, &workspace));
        assert!(!host_window_matches_page(&workspace_target, &control));

        let dock_target = resolve_host_page_target("dock.html", Some("workspace=w-00"))
            .ok_or_else(|| anyhow::anyhow!("missing dock target"))?;
        assert!(host_window_matches_page(&dock_target, &dock));
        assert!(!host_window_matches_page(&dock_target, &workspace));

        let preset_target =
            resolve_host_page_target("presets.html", Some("workspace=w-00&preset=p-00"))
                .ok_or_else(|| anyhow::anyhow!("missing presets target"))?;
        assert!(host_window_matches_page(&preset_target, &preset));
        assert!(!host_window_matches_page(&preset_target, &dock));

        let notify_target =
            resolve_host_page_target("dialog.html", Some("window_label=notify-n-1"))
                .ok_or_else(|| anyhow::anyhow!("missing notify target"))?;
        assert!(host_window_matches_page(&notify_target, &notify));
        assert!(!host_window_matches_page(&notify_target, &control));

        let auth_target = resolve_host_page_target(
            "dialog.html",
            Some("type=auth&window_label=auth-w-00-local-pet"),
        )
        .ok_or_else(|| anyhow::anyhow!("missing auth target"))?;
        assert!(host_window_matches_page(&auth_target, &auth));
        Ok(())
    }

    // 覆盖：查询参数百分号解码与边界输入。
    #[test]
    fn parses_query_parameters() {
        assert_eq!(
            query_param(Some("a=1&label=workspace%2Dw%2D00"), "label").as_deref(),
            Some("workspace-w-00")
        );
        assert_eq!(query_param(None, "label"), None);
        assert_eq!(
            query_param(Some("flag&label="), "label").as_deref(),
            Some("")
        );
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
