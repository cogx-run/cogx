// 插件 HTML 页面路由：一次 Core 往返取回注入输入，组装引导、主题链接与壁纸同步注入。

use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use axum::http::StatusCode;
use axum::response::Response;
use cogx_core::contract::PluginConfig;
use cogx_core::contract::PluginFaultKind;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMeta;
use cogx_core::contract::PluginTransportKind;
use cogx_core::contract::UiLanguage;
use cogx_core::contract::WorkspaceId;
use cogx_core::file::is_file_within_root;
use cogx_core::identity::Token;
use cogx_core::identity::TokenIdentity;
use cogx_core::plugin::has_reserved_entry;

use super::super::serve_static;
use super::super::with_policy;
use crate::server::assets;
use crate::server::injection;
use crate::server::theme;
use crate::state::ServerState;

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

// 处理需要注入引导数据的插件 HTML 页面：一次 Core 往返取回全部注入输入。
pub(super) async fn serve_plugin_page(
    state: &Arc<ServerState>,
    domain: String,
    request: Request<Body>,
    method: axum::http::Method,
    default_policy: String,
    relative: String,
) -> Response {
    let scale_percent = super::super::query_param(request.uri().query(), "__cogx_scale")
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
                injection::effective_navbar_enabled(core, &workspace_id, &plugin_id, &asset.meta)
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
    // 一般插件页注入壁纸同步脚本与完整配置：普通插件页作为事件源，壁纸镜像页作为接收端。
    let mirror_injection = if context.meta.weblet.is_none() {
        let role = if context.instance.is_wallpaper() {
            "wallpaper"
        } else {
            "source"
        };
        let scale = if context.instance.is_wallpaper() {
            scale_percent
        } else {
            100
        };
        let config = serde_json::json!({
            "role": role,
            "scale": scale,
            "sync_url": format!("ws://cogx.localhost:{}/__plugin_api/wallpaper-sync", state.port),
        });
        format!(
            "<script id=\"cogx-wallpaper-config\" type=\"application/json\">{}</script><script src=\"/__plugin_api/wallpaper.js\"></script>",
            cogx_core::html_inject::escape_json_for_html(config.to_string().as_str())
        )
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
