// 插件域请求：按 Host 定位运行实例与插件目录，处理主题资源、注入脚本与静态页面。

use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header::CACHE_CONTROL;
use axum::http::header::CONTENT_TYPE;
use axum::response::Response;
use cogx_core::contract::PluginConfig;
use cogx_core::contract::PluginFaultKind;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMeta;
use cogx_core::contract::PluginTransportKind;
use cogx_core::contract::UiLanguage;
use cogx_core::contract::WorkspaceId;
use cogx_core::file::decode_static_path;
use cogx_core::file::is_file_within_root;
use cogx_core::identity::Token;
use cogx_core::identity::TokenIdentity;
use cogx_core::plugin::has_reserved_entry;

use super::RAW_FETCH_HEADER;
use super::serve_static;
use super::with_policy;
use crate::server::assets;
use crate::server::theme;
use crate::state::ServerState;

/// 静态资源请求所需的最小上下文：确认实例在运行并拿到插件目录与自动重载开关。
struct PluginStaticContext {
    /// 插件源码根目录。
    directory: PathBuf,
    /// 是否开启源码变化自动重载。
    auto_reload: bool,
}

/// 插件 HTML 页面所需上下文：一次 Core 往返取回注入引导与主题链接的全部输入。
struct PluginPageContext {
    /// 注入脚本闭包持有的插件令牌。
    token: Token,
    /// 当前运行实例身份。
    instance: TokenIdentity,
    /// 插件源码根目录。
    directory: PathBuf,
    /// 扫描得到的插件元数据。
    meta: PluginMeta,
    /// 所属工作区短 ID。
    workspace_id: WorkspaceId,
    /// 插件标识。
    plugin_id: PluginId,
    /// 导航栏有效开关。
    navbar_enabled: bool,
    /// 当前生效的插件配置。
    config: PluginConfig,
    /// 当前界面语言。
    language: Option<UiLanguage>,
    /// 开发者模式开关：为 true 时一般插件 Solo 页面挂载开发者工具栏。
    developer_mode: bool,
    /// 主题页面 CSS 链接。
    theme_links: Vec<String>,
    /// 是否开启源码变化自动重载。
    auto_reload: bool,
    /// 用户是否授予外部静态资源 CSP 放宽项。
    allow_external_static: bool,
}

/// 插件页面上下文查询结果：实例不存在、源码目录缺失（需要上报故障）或上下文齐全。
enum PluginPageLookup {
    /// 实例、插件源码与运行配置齐全。
    Ready(Box<PluginPageContext>),
    /// 运行实例存在但插件源码目录不可用。
    MissingAsset {
        /// 所属工作区短 ID。
        workspace_id: WorkspaceId,
        /// 插件标识。
        plugin_id: PluginId,
    },
    /// 找不到对应运行实例。
    NotFound,
}

// 插件域资源：先按 Host 确认运行实例与插件目录，再放行注入脚本或静态资源。
// 静态资源线路按设计不逐请求校验令牌，以域与运行实例为边界。
pub(super) async fn handle_plugin(
    state: &Arc<ServerState>,
    domain: String,
    request: Request<Body>,
) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let policy = cogx_core::csp::plugin_csp(state.port, false);

    // 插件域主题只读资源路由：Host 已确定工作区，只需解析工作区并交给主题路由。
    if theme::is_theme_path(&path) {
        let lookup_domain = domain.clone();
        let workspace_id = match state
            .core
            .call(move |core| {
                core.with_tokens(|tokens| {
                    tokens
                        .find_by_domain(&lookup_domain)
                        .and_then(|(_, instance)| instance.workspace_id().cloned())
                })
            })
            .await
        {
            Ok(value) => value,
            Err(error) => {
                crate::state::log_core_call_failure(state, "http.plugin.theme_scope", &error);
                return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
            }
        };
        let Some(workspace_id) = workspace_id else {
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        };
        let segments = match theme::decode_theme_segments(&path) {
            Some(value) => value,
            None => return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy),
        };
        if segments.len() < 2 {
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        }
        let theme_id = segments[0].as_str();
        let relative = segments[1..].join("/");
        if !theme::is_allowed_theme_asset(&relative) {
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        }
        return theme::serve_theme_asset(state, Some(&workspace_id), theme_id, &relative, request)
            .await;
    }

    // 插件域保留路径：基础样式与注入脚本单独处理，其余 __plugin_api 一律 404。
    if path == theme::BASE_STYLE_ROUTE {
        return theme::serve_base_style(state, &method, &policy);
    }
    if path == "/__plugin_api/inject.js" {
        // 注入脚本只对运行中的实例下发；一次 Core 往返确认实例并取得目录。
        let lookup_domain = domain.clone();
        let directory = match state
            .core
            .call(move |core| {
                core.plugin_asset(&lookup_domain)
                    .map(|asset| asset.directory)
            })
            .await
        {
            Ok(value) => value,
            Err(error) => {
                crate::state::log_core_call_failure(state, "http.plugin.inject", &error);
                return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
            }
        };
        let Some(directory) = directory else {
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        };
        if has_reserved_entry(&directory) {
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        }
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
    if path == "/__plugin_api/wallpaper.js" {
        if method != axum::http::Method::GET && method != axum::http::Method::HEAD {
            return with_policy(
                assets::status_response(StatusCode::METHOD_NOT_ALLOWED),
                &policy,
            );
        }
        let lookup_domain = domain.clone();
        let exists = match state
            .core
            .call(move |core| core.plugin_asset(&lookup_domain).is_some())
            .await
        {
            Ok(value) => value,
            Err(error) => {
                crate::state::log_core_call_failure(state, "http.plugin.wallpaper_script", &error);
                false
            }
        };
        if !exists {
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        }
        let body = if method == axum::http::Method::HEAD {
            Body::empty()
        } else {
            Body::from(state.wallpaper_script.clone())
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
    if path == "/__plugin_api" || path.starts_with("/__plugin_api/") {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    let relative = match decode_static_path(&path) {
        Some(value) => value,
        None => return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy),
    };
    let raw_fetch = request.headers().get(RAW_FETCH_HEADER).is_some();
    let lower_relative = relative.to_ascii_lowercase();
    let is_html_candidate =
        path == "/" || lower_relative.ends_with(".html") || lower_relative.ends_with(".htm");
    let needs_page_injection = !raw_fetch && is_html_candidate;

    if needs_page_injection {
        return serve_plugin_page(state, domain, request, method, policy, relative).await;
    }

    // 裸静态资源只需要插件目录；一次 Core 往返完成实例检查与自动重载判定。
    let lookup_domain = domain.clone();
    let context = state
        .core
        .call(move |core| {
            let (_, instance) = core.with_tokens(|tokens| tokens.find_by_domain(&lookup_domain))?;
            let asset = core.plugin_asset(&lookup_domain)?;
            let auto_reload = match (instance.workspace_id(), instance.plugin_id()) {
                (Some(workspace_id), Some(plugin_id)) => match core.workspace_runtime(workspace_id)
                {
                    Ok(runtime) => runtime.entry_auto_reload(&plugin_id),
                    Err(_) => false,
                },
                _ => false,
            };
            Some(PluginStaticContext {
                directory: asset.directory,
                auto_reload,
            })
        })
        .await;
    let context = match context {
        Ok(value) => value,
        Err(error) => {
            crate::state::log_core_call_failure(state, "http.plugin.static", &error);
            return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
        }
    };
    let Some(context) = context else {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    };
    if has_reserved_entry(&context.directory) {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    if !is_file_within_root(&context.directory, &relative) {
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    let head_only = method == axum::http::Method::HEAD;
    serve_static(
        state,
        &context.directory,
        &policy,
        "",
        "",
        request,
        head_only,
        context.auto_reload,
    )
    .await
}

// 处理需要注入引导数据的插件 HTML 页面：一次 Core 往返取回全部注入输入。
async fn serve_plugin_page(
    state: &Arc<ServerState>,
    domain: String,
    request: Request<Body>,
    method: axum::http::Method,
    default_policy: String,
    relative: String,
) -> Response {
    let scale_percent = super::query_param(request.uri().query(), "__cogx_scale")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(100);
    let lookup_domain = domain.clone();
    let link_domain = domain.clone();
    let lookup = state
        .core
        .call(move |core| -> PluginPageLookup {
            let Some((token, instance)) =
                core.with_tokens(|tokens| tokens.find_by_domain(&lookup_domain))
            else {
                return PluginPageLookup::NotFound;
            };
            let Some(workspace_id) = instance.workspace_id().cloned() else {
                return PluginPageLookup::NotFound;
            };
            let Some(plugin_id) = instance.plugin_id() else {
                return PluginPageLookup::NotFound;
            };
            let Some(asset) = core.plugin_asset(&lookup_domain) else {
                return PluginPageLookup::MissingAsset {
                    workspace_id,
                    plugin_id,
                };
            };
            let allow_external_static = instance
                .auth()
                .map(|auth| auth.csp.static_assets)
                .unwrap_or(false);
            let is_wallpaper = instance.is_wallpaper();
            let navbar_enabled = if is_wallpaper {
                false
            } else {
                crate::server::injection::effective_navbar_enabled(
                    core,
                    &workspace_id,
                    &plugin_id,
                    &asset.meta,
                )
            };
            let config =
                core.effective_plugin_config(&workspace_id, &plugin_id, &asset.meta.config);
            let language = core.current_language();
            let developer_mode = !is_wallpaper && core.settings().get().developer_mode;
            let theme_links = theme::plugin_theme_links(core, &link_domain, &workspace_id);
            let auto_reload = match core.workspace_runtime(&workspace_id) {
                Ok(runtime) => runtime.entry_auto_reload(&plugin_id),
                Err(_) => false,
            };
            PluginPageLookup::Ready(Box::new(PluginPageContext {
                token,
                instance,
                directory: asset.directory,
                meta: asset.meta,
                workspace_id,
                plugin_id,
                navbar_enabled,
                config,
                language,
                developer_mode,
                theme_links,
                auto_reload,
                allow_external_static,
            }))
        })
        .await
        .unwrap_or(PluginPageLookup::NotFound);
    let context = match lookup {
        PluginPageLookup::Ready(value) => *value,
        PluginPageLookup::NotFound => {
            return with_policy(
                assets::status_response(StatusCode::NOT_FOUND),
                &default_policy,
            );
        }
        PluginPageLookup::MissingAsset {
            workspace_id,
            plugin_id,
        } => {
            report_page_load_failure(
                state,
                &domain,
                &workspace_id,
                &plugin_id,
                "plugin source directory is missing",
            )
            .await;
            return with_policy(
                assets::status_response(StatusCode::NOT_FOUND),
                &default_policy,
            );
        }
    };
    let workspace_id = context.workspace_id.clone();
    let plugin_id = context.plugin_id.clone();
    let policy = cogx_core::csp::plugin_csp(state.port, context.allow_external_static);
    if has_reserved_entry(&context.directory) {
        report_page_load_failure(
            state,
            &domain,
            &workspace_id,
            &plugin_id,
            "HTML page path hits a reserved plugin entry",
        )
        .await;
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    if !is_file_within_root(&context.directory, &relative) {
        report_page_load_failure(
            state,
            &domain,
            &workspace_id,
            &plugin_id,
            format!("HTTP 404 · {}", relative).as_str(),
        )
        .await;
        return with_policy(assets::status_response(StatusCode::NOT_FOUND), &policy);
    }
    let bootstrap = match cogx_core::contract::plugin_bootstrap_json(
        state.port,
        &context.token,
        &context.instance,
        &context.meta,
        PluginTransportKind::Ws,
        context.language,
        context.config,
        context.navbar_enabled,
        context.developer_mode,
    ) {
        Ok(value) => value,
        Err(error) => {
            let message = error.to_string();
            state.logger().log_system(
                "error",
                Some(&context.workspace_id),
                Some(&context.plugin_id),
                "http.plugin",
                "INTERNAL",
                Some(message.as_str()),
            );
            report_page_load_failure(
                state,
                &domain,
                &workspace_id,
                &plugin_id,
                format!("HTTP 500 · bootstrap failure: {message}").as_str(),
            )
            .await;
            return with_policy(
                assets::status_response(StatusCode::INTERNAL_SERVER_ERROR),
                &policy,
            );
        }
    };
    let base_link =
        cogx_core::html_inject::build_base_link_tag(&theme::plugin_base_style_link(&domain));
    // 一般插件页注入壁纸鼠标同步脚本：壁纸镜像页带壁纸配置，普通插件页作为事件源。
    let mirror_injection = if context.instance.is_wallpaper() {
        let config = serde_json::json!({
            "role": "wallpaper",
            "scale": scale_percent,
        });
        format!(
            "<script id=\"cogx-wallpaper-config\" type=\"application/json\">{}</script><script src=\"/__plugin_api/wallpaper.js\"></script>",
            cogx_core::html_inject::escape_json_for_html(config.to_string().as_str())
        )
    } else if context.meta.weblet.is_none() {
        "<script src=\"/__plugin_api/wallpaper.js\"></script>".to_string()
    } else {
        String::new()
    };
    let injection = format!(
        "{base_link}{}{mirror_injection}",
        cogx_core::html_inject::build_plugin_injection(&bootstrap)
    );
    let head_injection = cogx_core::html_inject::build_theme_link_tags(&context.theme_links);
    let head_only = method == axum::http::Method::HEAD;
    let response = serve_static(
        state,
        &context.directory,
        &policy,
        &injection,
        &head_injection,
        request,
        head_only,
        context.auto_reload,
    )
    .await;
    let status = response.status();
    if status == StatusCode::NOT_FOUND || status.is_server_error() {
        report_page_load_failure(
            state,
            &domain,
            &workspace_id,
            &plugin_id,
            format!("HTTP {} · {}", status.as_u16(), relative).as_str(),
        )
        .await;
    }
    response
}

// 插件 HTML 页面加载失败：作为运行时故障上报，由 dialog.html 故障窗提示用户。
async fn report_page_load_failure(
    state: &Arc<ServerState>,
    domain: &str,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    detail: &str,
) {
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let domain = domain.to_string();
    let detail = detail.to_string();
    let result = state
        .core
        .call(move |core| {
            core.report_fault(
                PluginFaultKind::PageLoadFailed,
                workspace_id,
                plugin_id,
                domain,
                detail.as_str(),
            );
        })
        .await;
    if let Err(error) = result {
        crate::state::log_core_call_failure(state, "http.plugin.page_load_failed", &error);
    }
}
