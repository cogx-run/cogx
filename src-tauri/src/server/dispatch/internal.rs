// 内部生命周期与状态同步方法分派：ready、page_ready、page_state。

use cogx_core::CogxError;
use cogx_core::contract::EventName;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::WorkspaceId;
use cogx_core::time::elapsed_ms_since;
use cogx_core::time::now_unix_ms;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;
use crate::window::WindowRequest;

/// `internal.ready` 入参：页面可见性与是否顶层文档。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ReadyParams {
    #[serde(default)]
    top: Option<bool>,
    #[serde(default)]
    visible: Option<bool>,
}

/// `internal.page_state` 入参：仅同步页面可见性。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PageStateParams {
    visible: bool,
}

/// `internal.start_dragging`：Solo 窗口拖拽区请求宿主开始拖动；Dock iframe 直接忽略。
pub(super) async fn handle_start_dragging(
    state: &ServerState,
    domain: &str,
) -> anyhow::Result<Value> {
    let domain = domain.to_string();
    let result = state
        .core
        .call(move |core| -> anyhow::Result<Value> {
            let instance = core.with_tokens(|tokens| tokens.lookup_by_domain(&domain));
            let Some(instance) = instance else {
                return Err(CogxError::not_found("plugin instance not found").into());
            };
            if instance.plugin_mode() == Some(PluginMode::Solo)
                && let Some(window_label) = instance.window_label().map(str::to_string)
                && !cogx_core::address::is_weblet_label(&window_label)
            {
                core.request_window(WindowRequest::StartDragging { window_label });
            }
            Ok(json!({ "ok": true }))
        })
        .await??;
    Ok(result)
}

/// `internal.open_devtools`：打开承载当前插件实例的 Webview 开发人员工具。
///
/// Dock 形态打开工作区主窗工具（iframe 在其中），Solo 形态打开对应小窗工具。
pub(super) async fn handle_open_devtools(
    state: &ServerState,
    domain: &str,
) -> anyhow::Result<Value> {
    let domain = domain.to_string();
    let result = state
        .core
        .call(move |core| -> anyhow::Result<Value> {
            let instance = core.with_tokens(|tokens| tokens.lookup_by_domain(&domain));
            let Some(instance) = instance else {
                return Err(CogxError::not_found("plugin instance not found").into());
            };
            let Some(window_label) = instance.window_label().map(str::to_string) else {
                return Err(CogxError::not_found("plugin instance window not found").into());
            };
            core.request_window(WindowRequest::OpenDevTools { window_label });
            Ok(json!({ "ok": true }))
        })
        .await??;
    Ok(result)
}

/// `internal.open_plugin_settings`：从插件页导航栏打开控制中心并定位当前插件设置。
///
/// 与宿主 `ui.open_control_settings` 走同一套定位与主题上下文：先切主题上下文，再推送 `view.settings_requested` 与 `theme.links_changed`。
pub(super) async fn handle_open_plugin_settings(
    state: &std::sync::Arc<ServerState>,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> anyhow::Result<Value> {
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    {
        let mut guard = cogx_core::lock_recover(&state.control_theme_context);
        guard.update("workspace".to_string(), Some(workspace_id.clone()));
    }
    let panel_data = json!({
        "workspace_id": workspace_id.as_str(),
        "plugin_id": plugin_id.as_str(),
        "panel": "plugins",
    });
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        Some(&plugin_id),
        "control.locate",
        "OK",
        Some(
            format!(
                "workspace={} plugin={} panel=plugins",
                workspace_id.as_str(),
                plugin_id.as_str()
            )
            .as_str(),
        ),
    );
    let port = state.port;
    let theme_workspace = workspace_id.clone();
    state
        .core
        .call(move |core| {
            core.emit_settings_open(panel_data);
            crate::server::theme::push_theme_links(
                core,
                port,
                Some(&theme_workspace),
                Some(cogx_core::CONTROL_WINDOW_LABEL),
            );
            core.request_window(WindowRequest::OpenControl);
        })
        .await?;
    Ok(json!({ "ok": true }))
}

/// 内部 ready 握手：首次将实例从 loading 切到 ready 并记录启动耗时；顶层页面登记可见性基线。
pub(super) async fn handle_ready(
    state: &std::sync::Arc<ServerState>,
    connection_id: PageConnectionId,
    domain: &str,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ReadyParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid internal.ready params: {error}"))
    })?;
    // 同源子页面只建立连接；ready 握手、启动日志、批量启动与导航栏样式推送都只认顶层页面。
    if !parsed.top.unwrap_or(true) {
        return Ok(json!({
            "ok": true,
            "state_sync_interval_ms": 0,
        }));
    }
    let domain = domain.to_string();
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let visible = parsed.visible.unwrap_or(true);
    let result = state
        .core
        .call(move |core| -> anyhow::Result<Value> {
            let outcome = core.with_tokens_mut(|tokens| tokens.mark_ready(&domain))?;
            if outcome.transitioned {
                let elapsed = elapsed_ms_since(outcome.started_at);
                core.logger().log_startup(
                    "info",
                    &workspace_id,
                    &plugin_id,
                    "plugin_api_ready",
                    elapsed,
                    None,
                    outcome.started_at,
                );
                core.spawn_memory_estimate(&domain);
            }
            core.connections()
                .register_page_state(connection_id, visible, now_unix_ms());
            crate::server::injection::push_injections_for_ready(
                core,
                connection_id,
                &workspace_id,
                &plugin_id,
                &domain,
            );
            Ok(json!({
                "ok": true,
                "state_sync_interval_ms": core.state_sync_interval_ms(),
            }))
        })
        .await??;
    Ok(result)
}

/// 页面可见性同步：刷新最近同步时间并保存可见性；可见性翻转时向该页面推送 `visibility-change` 事件。
pub(super) async fn handle_page_state(
    state: &ServerState,
    connection_id: PageConnectionId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PageStateParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid internal.page_state params: {error}"))
    })?;
    let visible = parsed.visible;
    state
        .core
        .call(move |core| -> anyhow::Result<()> {
            let now = now_unix_ms();
            let changed = core
                .connections()
                .record_page_state(connection_id, visible, now);
            if let Some(visible) = changed {
                let event = EventName::parse("visibility-change")?;
                let payload =
                    serde_json::to_value(cogx_core::contract::PluginVisibilityChangePayload {
                        visible,
                    })?;
                let bytes = crate::server::push::encode_push(&event, payload, false, &[])?;
                core.send_frame(connection_id, bytes);
            }
            Ok(())
        })
        .await??;
    Ok(json!({ "ok": true }))
}

/// 页面 load 仅记录启动阶段一次；多页面插件后续导航不再重复写启动日志。
pub(super) async fn handle_page_ready(
    state: &ServerState,
    domain: &str,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: ReadyParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid internal.page_ready params: {error}"))
    })?;
    if !parsed.top.unwrap_or(true) {
        return Ok(json!({ "ok": true }));
    }
    let domain = domain.to_string();
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    state
        .core
        .call(move |core| -> anyhow::Result<()> {
            let (started_at, first_record) =
                core.with_tokens_mut(|tokens| -> anyhow::Result<(i64, bool)> {
                    let started_at = match tokens.lookup_by_domain(&domain) {
                        Some(instance) => instance.started_at().unwrap_or_else(now_unix_ms),
                        None => {
                            return Err(CogxError::not_found("instance not found").into());
                        }
                    };
                    let first = tokens.mark_page_ready(&domain)?;
                    Ok((started_at, first))
                })?;
            if !first_record {
                return Ok(());
            }
            let elapsed = elapsed_ms_since(started_at);
            // Weblet 加载远程站点，慢启动阈值放宽到 30 秒；本地插件为 10 秒。
            let is_weblet = core
                .plugin_asset(&domain)
                .map(|asset| asset.meta.weblet.is_some())
                .unwrap_or(false);
            let slow_threshold_ms = if is_weblet {
                cogx_core::contract::SLOW_START_WEBLET_SECS * 1000
            } else {
                cogx_core::contract::SLOW_START_SOLO_SECS * 1000
            };
            if elapsed > slow_threshold_ms {
                core.logger().log_startup(
                    "warn",
                    &workspace_id,
                    &plugin_id,
                    "page_ready",
                    elapsed,
                    Some("slow page load"),
                    started_at,
                );
            } else {
                core.logger().log_startup(
                    "info",
                    &workspace_id,
                    &plugin_id,
                    "page_ready",
                    elapsed,
                    None,
                    started_at,
                );
            }
            Ok(())
        })
        .await??;
    Ok(json!({ "ok": true }))
}
