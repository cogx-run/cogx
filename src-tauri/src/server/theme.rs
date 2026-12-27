//! 主题样式注入与只读资源路由：宿主页与插件页按作用域加载主题 CSS，导航栏样式由 Rust 内联资源。

use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use axum::http::header::CONTENT_SECURITY_POLICY;
use axum::response::Response;

use cogx_core::contract::EventName;
use cogx_core::contract::WorkspaceId;
use cogx_core::file::is_file_within_root;
use cogx_core::file::validate_relative_path;
use cogx_core::identity::WindowKind;
use cogx_core::runtime::state::CoreRuntime;
use cogx_core::theme::ScannedTheme;
use serde_json::json;

use super::assets;
use super::push::encode_push;
use super::route::HostPage;
use crate::state::ServerState;

/// CogX 基础样式：默认基调与公共变量，宿主 UI 与一般插件页都默认加载。
pub const BASE_STYLE_ROUTE: &str = "/__plugin_api/cogx-base.css";

/// 宿主域基础样式路由：宿主 UI 同样在 head 最前加载同一份基础样式。
pub const HOST_BASE_STYLE_ROUTE: &str = "/__cogx_base.css";

/// 插件域基础样式地址：与插件页面同源，供 HTML 注入时放在 head 最前。
pub fn plugin_base_style_link(plugin_domain: &str) -> String {
    format!("http://{plugin_domain}{BASE_STYLE_ROUTE}")
}

/// 宿主域基础样式地址：与宿主页面同源，独立于 UI 自身样式存在。
pub fn host_base_style_link(port: u16) -> String {
    format!("http://cogx.localhost:{port}{HOST_BASE_STYLE_ROUTE}")
}

/// 返回基础样式响应：只读、无缓存，供宿主域与插件域路由复用。
pub fn serve_base_style(
    state: &ServerState,
    method: &axum::http::Method,
    policy: &str,
) -> Response {
    if method != axum::http::Method::GET && method != axum::http::Method::HEAD {
        let mut response = assets::status_response(StatusCode::METHOD_NOT_ALLOWED);
        insert_policy_header(&mut response, policy);
        return response;
    }
    let body = if method == axum::http::Method::HEAD {
        Body::empty()
    } else {
        Body::from(state.base_style.clone())
    };
    let mut response = Response::new(body);
    response.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static("text/css; charset=utf-8"),
    );
    response.headers_mut().insert(
        CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-cache"),
    );
    insert_policy_header(&mut response, policy);
    response
}

// 给基础样式响应补上内容安全策略头。
fn insert_policy_header(response: &mut Response, policy: &str) {
    if let Ok(value) = axum::http::HeaderValue::from_str(policy) {
        response
            .headers_mut()
            .insert(CONTENT_SECURITY_POLICY, value);
    }
}

/// 宿主页主题链接：按页面作用域与工作区上下文解析当前主题并拼出样式地址。
pub async fn host_theme_links(
    state: &ServerState,
    page: HostPage,
    owner: &str,
    workspace_id: Option<&WorkspaceId>,
) -> Vec<String> {
    let port = state.port;
    let owner = owner.to_string();
    let workspace_id = workspace_id.cloned();
    let result = state
        .core
        .call(move |core| {
            host_theme_links_from_core(core, port, page, &owner, workspace_id.as_ref())
        })
        .await;
    match result {
        Ok(links) => links,
        Err(error) => {
            state.logger().log_system(
                "warn",
                None,
                None,
                "theme.resolve",
                "INTERNAL",
                Some(error.to_string().as_str()),
            );
            Vec::new()
        }
    }
}

// 按分组顺序把主题样式路径拼成完整地址；`base` 以 `/` 结尾。
fn theme_links(base: &str, groups: &[&[String]]) -> Vec<String> {
    let mut links: Vec<String> = Vec::new();
    for group in groups {
        for path in *group {
            links.push(format!("{base}{}", normalize_theme_relative(path.as_str())));
        }
    }
    links
}

// 拼出指定宿主窗口页面的主题样式地址。
fn theme_link_urls(port: u16, page: HostPage, owner: &str, theme: &ScannedTheme) -> Vec<String> {
    let base = format!(
        "http://cogx.localhost:{}/__cogx_theme/{}/{}/{}/",
        port,
        page.theme_scope(),
        owner,
        theme.theme_id
    );
    let style = &theme.meta.style;
    let extra = match page {
        HostPage::Control => &style.control,
        HostPage::Workspace => &style.workspace,
        HostPage::Dock => &style.dock,
        HostPage::Presets => &style.presets,
        HostPage::Dialog => &style.dialog,
    };
    theme_links(&base, &[&style.common, extra])
}

/// 用 Core 内存里的主题解析结果同步拼出指定窗口页面的主题链接。
pub fn host_theme_links_from_core(
    core: &CoreRuntime,
    port: u16,
    page: HostPage,
    owner: &str,
    workspace_id: Option<&WorkspaceId>,
) -> Vec<String> {
    let theme = match workspace_id {
        Some(id) => core.resolve_workspace_theme(id),
        None => core.resolve_control_theme(),
    };
    let Some(theme) = theme else {
        return Vec::new();
    };
    theme_link_urls(port, page, owner, &theme)
}

/// 主题变化或控制中心上下文变化后，向宿主窗口主动推送 `theme-links`。
///
/// `only_window` 为空时推给全部宿主窗口；控制中心窗口使用 `control_workspace` 覆盖主题来源。
pub fn push_theme_links(
    core: &CoreRuntime,
    port: u16,
    control_workspace: Option<&WorkspaceId>,
    only_window: Option<&str>,
) {
    let Ok(event) = EventName::parse(cogx_core::contract::HOST_EVENT_THEME_LINKS) else {
        return;
    };
    let connections = core.connections().host_connections_snapshot();
    for connection in connections {
        if let Some(label) = only_window
            && connection.window_label.as_deref() != Some(label)
        {
            continue;
        }
        let Some(page) = super::route::host_page_of(connection.window_kind) else {
            continue;
        };
        let workspace_id = match connection.window_kind {
            WindowKind::Control => control_workspace,
            _ => connection.workspace_id.as_ref(),
        };
        let owner = match workspace_id {
            Some(id) => id.as_str().to_string(),
            None => "cogx-control".to_string(),
        };
        let links = host_theme_links_from_core(core, port, page, &owner, workspace_id);
        let frame = match encode_push(&event, json!({ "links": links }), false, &[]) {
            Ok(value) => value,
            Err(error) => {
                core.logger().log_system(
                    "warn",
                    None,
                    None,
                    "theme.push",
                    "ENCODE_FAILED",
                    Some(error.to_string().as_str()),
                );
                continue;
            }
        };
        core.send_frame(connection.connection_id, frame);
    }
}

/// 一般插件页主题链接：只返回主题 CSS；基础样式由宿主固定在 head 最前注入，不参与主题切换。
pub fn plugin_theme_links(
    core: &CoreRuntime,
    plugin_domain: &str,
    workspace_id: &WorkspaceId,
) -> Vec<String> {
    let Some(theme) = core.resolve_workspace_theme(workspace_id) else {
        return Vec::new();
    };
    let base = format!("http://{plugin_domain}/__cogx_theme/{}/", theme.theme_id);
    theme_links(&base, &[&theme.meta.style.common, &theme.meta.style.plugin])
}

// 读取主题 common 样式里的自定义属性，按出现顺序返回。
fn theme_common_variables(theme: &ScannedTheme) -> Vec<(String, String)> {
    let mut variables: Vec<(String, String)> = Vec::new();
    for path in &theme.meta.style.common {
        let normalized = normalize_theme_relative(path);
        let full = theme.directory.join(normalized);
        if let Ok(css) = cogx_fs::read_to_string(&full) {
            variables.extend(cogx_core::theme::extract_css_variables(&css));
        }
    }
    variables
}

// 只保留规则直接或间接引用到的变量，避免把整份基调变量注入第三方页面。
fn select_referenced_variables(
    variables: Vec<(String, String)>,
    rules: &str,
) -> Vec<(String, String)> {
    let mut needed = cogx_core::theme::extract_css_var_references(rules);
    let mut index = 0usize;
    while index < needed.len() {
        let current = needed[index].clone();
        for (name, value) in &variables {
            if name != &current {
                continue;
            }
            for reference in cogx_core::theme::extract_css_var_references(value) {
                if !needed.contains(&reference) {
                    needed.push(reference);
                }
            }
        }
        index += 1;
    }
    variables
        .into_iter()
        .filter(|(name, _)| needed.contains(name))
        .collect()
}

/// 读取工作区当前主题的导航栏样式：注入主题公共变量，再追加导航栏专属 CSS 并内联相对资源。
///
/// Weblet 页面不加载主题 `common` 样式，Shadow DOM 也无法读取文档 `:root` 变量；
/// 这里把 `common` 里的自定义属性改写到 `:host`，让导航栏始终跟随当前主题色。
pub fn navbar_theme_css(core: &CoreRuntime, workspace_id: &WorkspaceId) -> Option<String> {
    let theme = core.resolve_workspace_theme(workspace_id)?;
    let mut output = String::new();
    let variables = theme_common_variables(&theme);
    if !variables.is_empty() {
        output.push_str(":host{");
        for (name, value) in variables {
            output.push_str(&name);
            output.push(':');
            output.push_str(&value);
            output.push(';');
        }
        output.push('}');
    }
    if let Some(relative) = theme.meta.style.navbar.as_deref() {
        let normalized = normalize_theme_relative(relative);
        let path = theme.directory.join(normalized);
        if let Ok(css) = cogx_fs::read_to_string(&path) {
            output.push_str(&cogx_core::inline_css_url_assets(&theme.directory, &css));
        }
    }
    if output.is_empty() {
        None
    } else {
        Some(output)
    }
}

/// Weblet 文档级基础样式：当前主题变量 + 基础样式里的滚动条与选区规则。
///
/// 不注入完整 `cogx-base.css`：其中的盒模型、表单与全局 reset 会破坏第三方站点布局；
/// 只把变量与滚动条/选区子集写进远程页面，保证滚动条与 CogX 其它位置完全一致。
/// 变量统一加 `--cogx-` 前缀并改写规则里的 `var()` 引用，避免覆盖站点自身的通用变量名。
pub fn weblet_document_css(
    core: &CoreRuntime,
    workspace_id: &WorkspaceId,
    base_style: &str,
) -> String {
    let rules = cogx_core::theme::extract_css_rules(base_style, |selector| {
        selector.contains("::-webkit-scrollbar") || selector == "::selection"
    });
    if rules.is_empty() {
        return String::new();
    }
    let mut variables = cogx_core::theme::extract_css_variables(base_style);
    if let Some(theme) = core.resolve_workspace_theme(workspace_id) {
        variables.extend(theme_common_variables(&theme));
    }
    let variables = select_referenced_variables(variables, &rules);
    let mut output = String::new();
    if !variables.is_empty() {
        output.push_str(":root{");
        for (name, value) in variables {
            output.push_str(&cogx_core::theme::prefix_css_variable_name(
                &name, "--cogx-",
            ));
            output.push(':');
            output.push_str(&cogx_core::theme::prefix_css_var_references(
                &value, "--cogx-",
            ));
            output.push(';');
        }
        output.push('}');
    }
    output.push_str(&cogx_core::theme::prefix_css_var_references(
        &rules, "--cogx-",
    ));
    output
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
    let resolved = state
        .core
        .call(move |core| core.resolve_visible_theme(lookup_workspace.as_ref(), &lookup_theme))
        .await;
    let theme = match resolved {
        Ok(Some(value)) => value,
        Ok(None) => return assets::status_response(StatusCode::NOT_FOUND),
        Err(error) => {
            state.logger().log_system(
                "warn",
                None,
                None,
                "theme.resolve",
                "INTERNAL",
                Some(error.to_string().as_str()),
            );
            return assets::status_response(StatusCode::NOT_FOUND);
        }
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
pub fn normalize_theme_relative(path: &str) -> &str {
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

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::BASE_STYLE_ROUTE;
    use super::HOST_BASE_STYLE_ROUTE;
    use super::host_base_style_link;
    use super::plugin_base_style_link;
    use super::push_theme_links;
    use crate::test_support::create_temp_root;
    use cogx_core::GlobalSettingsStore;
    use cogx_core::MountSourceRegistry;
    use cogx_core::TokenTable;
    use cogx_core::WorkspaceRegistry;
    use cogx_core::contract::WorkspaceId;
    use cogx_core::identity::TokenIdentity;
    use cogx_core::identity::WindowKind;
    use cogx_core::logs::JsonlLogger;
    use cogx_core::runtime::ports::FallbackClockPort;
    use cogx_core::runtime::ports::NoopEventSink;
    use cogx_core::runtime::ports::NoopMetricsPort;
    use cogx_core::runtime::ports::NoopWindowPort;
    use cogx_core::runtime::state::CoreRuntime;
    use cogx_core::runtime::state::CoreRuntimeConfig;
    use cogx_core::runtime::state::HostConnection;
    use cogx_core::runtime::state::WorkspaceService;
    use std::path::PathBuf;
    use std::sync::Arc;

    // 覆盖：宿主域与插件域基础样式地址固定且互相独立。
    #[test]
    fn base_style_links_are_stable() {
        assert_eq!(BASE_STYLE_ROUTE, "/__plugin_api/cogx-base.css");
        assert_eq!(HOST_BASE_STYLE_ROUTE, "/__cogx_base.css");
        assert_eq!(
            plugin_base_style_link("demo.local.w-00.localhost"),
            "http://demo.local.w-00.localhost/__plugin_api/cogx-base.css"
        );
        assert_eq!(
            host_base_style_link(4321),
            "http://cogx.localhost:4321/__cogx_base.css"
        );
    }

    // 组装最小 CoreRuntime，仅用于验证主题链接推送的路由过滤。
    fn create_core(log_root: PathBuf) -> anyhow::Result<CoreRuntime> {
        let mut tokens = TokenTable::new();
        tokens.issue(TokenIdentity::control("control".to_string()))?;
        let registry_path = log_root.join("workspaces.json");
        let settings_path = log_root.join("settings.json");
        let mount_sources = Arc::new(MountSourceRegistry::load(log_root.join("sources")));
        Ok(CoreRuntime::new(CoreRuntimeConfig {
            tokens,
            connections: Default::default(),
            state_sync_interval_ms: 0,
            fault_sender: None,
            workspace: WorkspaceService::new(WorkspaceRegistry::load(registry_path)),
            plugin_resources: Default::default(),
            ready_timeout_secs: 0,
            built_in_root: PathBuf::new(),
            logger: JsonlLogger::new(log_root),
            timers: None,
            clock: Arc::new(FallbackClockPort),
            settings: GlobalSettingsStore::load(settings_path),
            startup_show_control: true,
            limits: Default::default(),
            dialogs: Default::default(),
            mount_sources,
            pending_settings_open: None,
            window_port: Arc::new(NoopWindowPort),
            metrics_port: Arc::new(NoopMetricsPort),
            event_sink: Arc::new(NoopEventSink),
        }))
    }

    // 覆盖：Weblet 文档样式只带 --cogx- 前缀变量与滚动条/选区规则，不注入整份基础 reset。
    #[test]
    fn weblet_document_css_prefixes_variables_and_keeps_scrollbar_rules() -> anyhow::Result<()> {
        let root = create_temp_root("weblet-document-css")?;
        let core = create_core(root.join("logs"))?;
        let workspace_id = WorkspaceId::parse("w-00")?;
        let base = "@layer base{:root{--primary:#171b1f;--foreground:#0f0f10;--cogx-titlebar-height:2.25rem}body{margin:0}::selection{background:var(--primary)}::-webkit-scrollbar-thumb{background-color:color-mix(in srgb,var(--foreground) 28%,transparent)}}";
        let css = super::weblet_document_css(&core, &workspace_id, base);
        assert!(css.contains("--cogx-primary:#171b1f"));
        assert!(css.contains("--cogx-foreground:#0f0f10"));
        assert!(!css.contains("--cogx-titlebar-height"));
        assert!(!css.contains("--primary:"));
        assert!(!css.contains("body{"));
        assert!(css.contains("::selection{background:var(--cogx-primary)}"));
        assert!(css.contains("var(--cogx-foreground)"));
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：指定窗口推送只发目标连接；不指定时向控制中心与工作区窗口都推送 theme-links。
    #[test]
    fn push_theme_links_targets_matching_host_connections() -> anyhow::Result<()> {
        let root = create_temp_root("theme-push-links")?;
        let core = create_core(root.join("logs"))?;
        let workspace_id = WorkspaceId::parse("w-00")?;
        let connections = core.connections();
        let (control_id, _control_tx, mut control_rx) = connections.register();
        connections.register_host(
            control_id,
            HostConnection {
                connection_id: control_id,
                window_kind: WindowKind::Control,
                window_label: Some(cogx_core::CONTROL_WINDOW_LABEL.to_string()),
                workspace_id: None,
            },
        );
        let (workspace_conn_id, _workspace_tx, mut workspace_rx) = connections.register();
        connections.register_host(
            workspace_conn_id,
            HostConnection {
                connection_id: workspace_conn_id,
                window_kind: WindowKind::Workspace,
                window_label: Some("workspace-w-00".to_string()),
                workspace_id: Some(workspace_id.clone()),
            },
        );
        push_theme_links(
            &core,
            4321,
            Some(&workspace_id),
            Some(cogx_core::CONTROL_WINDOW_LABEL),
        );
        let frame = control_rx.try_recv()?;
        assert!(String::from_utf8_lossy(&frame).contains("theme-links"));
        assert!(workspace_rx.try_recv().is_err());
        push_theme_links(&core, 4321, Some(&workspace_id), None);
        assert!(workspace_rx.try_recv().is_ok());
        assert!(control_rx.try_recv().is_ok());
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
