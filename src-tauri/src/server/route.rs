use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::Request;
use axum::http::StatusCode;
use axum::response::Response;
use cogx_core::contract::PresetId;
use cogx_core::contract::WorkspaceId;
use cogx_core::file::is_file_within_root;
use cogx_core::identity::HostCapability;
use cogx_core::identity::TokenIdentity;
use cogx_core::identity::WindowKind;
use percent_encoding::percent_decode_str;

use super::assets;
use super::auth::HostRoute;
use super::theme;
use crate::state::ServerState;

mod plugin;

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

/// 宿主页面类型：全部 5 个入口都从同一个宿主域按路径提供。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HostPage {
    Control,
    Workspace,
    Dock,
    Presets,
    File,
    Detail,
    Dialog,
}

impl HostPage {
    /// 主题资源路由的作用域段。
    pub(crate) fn theme_scope(self) -> &'static str {
        match self {
            Self::Control => "theme-control",
            Self::Workspace => "theme-workspace",
            Self::Dock => "theme-dock",
            Self::Presets => "theme-presets",
            Self::File => "theme-file",
            Self::Detail => "theme-detail",
            Self::Dialog => "theme-dialog",
        }
    }

    /// 由主题资源路由的作用域段反查宿主页面类型。
    pub(crate) fn from_theme_scope(scope: &str) -> Option<Self> {
        [
            Self::Control,
            Self::Workspace,
            Self::Dock,
            Self::Presets,
            Self::File,
            Self::Detail,
            Self::Dialog,
        ]
        .into_iter()
        .find(|page| page.theme_scope() == scope)
    }
}

/// 把宿主窗口类型映射到页面类型；插件承载窗口没有独立页面作用域。
pub(crate) fn host_page_of(kind: WindowKind) -> Option<HostPage> {
    match kind {
        WindowKind::Control => Some(HostPage::Control),
        WindowKind::Workspace => Some(HostPage::Workspace),
        WindowKind::Dock => Some(HostPage::Dock),
        WindowKind::Presets => Some(HostPage::Presets),
        WindowKind::FilePreview => Some(HostPage::File),
        WindowKind::Detail => Some(HostPage::Detail),
        WindowKind::DialogNotify
        | WindowKind::DialogConfirm
        | WindowKind::DialogFault
        | WindowKind::DialogAuth => Some(HostPage::Dialog),
        WindowKind::Solo | WindowKind::DockPlugin | WindowKind::Wallpaper => None,
    }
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
                | HostPage::File
                | HostPage::Detail
                | HostPage::Dialog
        )
    )
}

/// 按路径识别 7 个宿主页面入口。
pub(crate) fn host_page_from_path(relative: &str) -> Option<HostPage> {
    match relative {
        "index.html" => Some(HostPage::Control),
        "workspace.html" => Some(HostPage::Workspace),
        "dock.html" => Some(HostPage::Dock),
        "presets.html" => Some(HostPage::Presets),
        "file.html" => Some(HostPage::File),
        "detail.html" => Some(HostPage::Detail),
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
            let window_label = query_param(query, "window_label")
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| {
                    cogx_core::address::preset_window_label(&workspace_id, &preset_id)
                });
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: Some(workspace_id),
                preset_id: Some(preset_id),
            })
        }
        HostPage::File => {
            let workspace_text = query_param(query, "workspace")?;
            let workspace_id = WorkspaceId::parse(&workspace_text).ok()?;
            let window_label =
                query_param(query, "window_label").filter(|value| !value.is_empty())?;
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: Some(workspace_id),
                preset_id: None,
            })
        }
        HostPage::Detail => {
            let workspace_text = query_param(query, "workspace")?;
            let workspace_id = WorkspaceId::parse(&workspace_text).ok()?;
            let window_label =
                query_param(query, "window_label").filter(|value| !value.is_empty())?;
            Some(HostPageTarget {
                page,
                window_label,
                workspace_id: Some(workspace_id),
                preset_id: None,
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
        HostPage::Control => identity.window_kind() == WindowKind::Control,
        HostPage::Workspace => {
            identity.window_kind() == WindowKind::Workspace
                && identity.workspace_id() == target.workspace_id.as_ref()
        }
        HostPage::Dock => {
            identity.window_kind() == WindowKind::Dock
                && identity.workspace_id() == target.workspace_id.as_ref()
                && identity.capability() == Some(&HostCapability::Dock)
        }
        HostPage::Presets => {
            identity.window_kind() == WindowKind::Presets
                && identity.workspace_id() == target.workspace_id.as_ref()
                && match target.preset_id.clone() {
                    Some(preset_id) => {
                        identity.capability() == Some(&HostCapability::Preset(preset_id))
                    }
                    None => false,
                }
        }
        HostPage::File => {
            identity.window_kind() == WindowKind::FilePreview
                && identity.workspace_id() == target.workspace_id.as_ref()
                && identity.window_label() == Some(target.window_label.as_str())
        }
        HostPage::Detail => {
            identity.window_kind() == WindowKind::Detail
                && identity.workspace_id() == target.workspace_id.as_ref()
                && identity.window_label() == Some(target.window_label.as_str())
        }
        HostPage::Dialog => {
            matches!(
                identity.window_kind(),
                WindowKind::DialogNotify
                    | WindowKind::DialogConfirm
                    | WindowKind::DialogFault
                    | WindowKind::DialogAuth
            ) && identity.window_label() == Some(target.window_label.as_str())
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
