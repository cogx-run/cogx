//! 页面注入通道的宿主实现：仅保留样式注入（导航栏主题样式），不再推送模板与脚本。
//!
//! 复用双向二进制通信线路的 WS / IPC 推送帧，不另建连接；帧本身不逐帧携带令牌，
//! 只发往已通过令牌认证并登记到实例的顶层页面连接。插件不能发送也不能订阅 `_cogx_*`。

use cogx_core::contract::EventName;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMeta;
use cogx_core::contract::WorkspaceId;
use cogx_core::injection::INJECT_EVENT;
use cogx_core::plugin_domain;
use cogx_core::runtime::state::CoreRuntime;
use serde_json::json;

use super::push::encode_push;
use super::theme::navbar_theme_css;

/// 导航栏主题样式注入项标识。
pub const NAVBAR_THEME_ID: &str = "navbar-theme";

/// Weblet 文档级基础样式注入项标识（滚动条与选区子集）。
pub const DOCUMENT_CSS_TARGET: &str = "document-css";

/// 计算导航栏有效开关：用户覆盖优先，其次 Weblet 默认开启，一般插件按 `meta.navbar`。
pub fn effective_navbar_enabled(
    state: &CoreRuntime,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    meta: &PluginMeta,
) -> bool {
    let user_override = match state.workspace_runtime(workspace_id) {
        Ok(runtime) => runtime.entry_navbar(plugin_id),
        Err(_) => None,
    };
    meta.resolve_navbar_enabled(user_override)
}

/// 页面 `internal.ready` 后推送导航栏主题样式；导航栏结构由 plugin-api 自身挂载。
pub fn push_injections_for_ready(
    state: &CoreRuntime,
    connection_id: PageConnectionId,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    domain: &str,
) {
    let meta = {
        let assets = state.plugin_resources().assets();
        assets.get(domain).map(|asset| asset.meta.clone())
    };
    let Some(meta) = meta else {
        return;
    };
    // Weblet 的导航栏样式已随引擎初始化脚本同步注入，不走 `_cogx_inject` 异步推送。
    if meta.weblet.is_some() {
        return;
    }
    if !effective_navbar_enabled(state, workspace_id, plugin_id, &meta) {
        return;
    }
    push_navbar_theme_style(state, connection_id, workspace_id, false);
}

/// 导航栏开关变化后向运行实例的顶层页面连接即时推送开关状态与主题样式。
pub fn push_navbar_change(
    state: &CoreRuntime,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    enabled: bool,
) {
    let source = match plugin_id.source() {
        Ok(value) => value,
        Err(_) => return,
    };
    let plugin_name = match plugin_id.plugin_name() {
        Ok(value) => value,
        Err(_) => return,
    };
    let domain = plugin_domain(&plugin_name, &source, workspace_id);
    let connections = top_connections_for_domain(state, &domain);
    if connections.is_empty() {
        return;
    }
    let state_frame = match encode_navbar_state(enabled) {
        Ok(frame) => frame,
        Err(error) => {
            log_navbar_encode_failure(
                state,
                workspace_id,
                plugin_id,
                &format!("encode navbar state failed: {error}"),
            );
            return;
        }
    };
    for connection in &connections {
        state.send_frame(*connection, state_frame.clone());
    }
    // 开关即时推送对 Weblet 同样生效；重新开启时同步补发导航栏主题样式。
    if enabled {
        for connection in connections {
            push_navbar_theme_style(state, connection, workspace_id, false);
        }
    }
}

/// 主题切换后向对应工作区插件顶层页面推送最新导航栏样式；一般插件另推页面主题链接，
/// Weblet 另推文档级基础样式（滚动条/选区），让窗口内滚动条颜色同步跟随主题。
pub fn push_theme_change(
    state: &CoreRuntime,
    workspace_id: Option<&WorkspaceId>,
    base_style: &str,
) {
    let Some(workspace_id) = workspace_id else {
        return;
    };
    let targets: Vec<(PageConnectionId, String, bool)> = state.with_tokens(|tokens| {
        let mut list: Vec<(PageConnectionId, String, bool)> = Vec::new();
        for entry in tokens.plugin_instances() {
            if entry.workspace_id() != Some(workspace_id) {
                continue;
            }
            let Some(plugin_id) = entry.plugin_id() else {
                continue;
            };
            let source = match plugin_id.source() {
                Ok(value) => value,
                Err(_) => continue,
            };
            let plugin_name = match plugin_id.plugin_name() {
                Ok(value) => value,
                Err(_) => continue,
            };
            let domain = plugin_domain(&plugin_name, &source, workspace_id);
            let is_weblet = {
                let assets = state.plugin_resources().assets();
                assets
                    .get(&domain)
                    .map(|asset| asset.meta.weblet.is_some())
                    .unwrap_or(false)
            };
            for connection in entry.page_connections().iter().copied() {
                if state.connections().is_top_connection(connection) {
                    list.push((connection, domain.clone(), is_weblet));
                }
            }
        }
        list
    });
    for (connection, domain, is_weblet) in targets {
        // 导航栏样式对 Weblet 也即时生效；页面主题链接只推给一般插件页。
        push_navbar_theme_style(state, connection, workspace_id, true);
        if is_weblet {
            let document_css = super::theme::weblet_document_css(state, workspace_id, base_style);
            match encode_document_css(&document_css) {
                Ok(frame) => {
                    state.send_frame(connection, frame);
                }
                Err(error) => {
                    state.logger().log_system(
                        "warn",
                        Some(workspace_id),
                        None,
                        "injection.document_css",
                        "ENCODE_FAILED",
                        Some(format!("error={error}").as_str()),
                    );
                }
            }
            continue;
        }
        let links = super::theme::plugin_theme_links(state, &domain, workspace_id);
        match encode_theme_links(&links) {
            Ok(frame) => {
                state.send_frame(connection, frame);
            }
            Err(error) => {
                state.logger().log_system(
                    "warn",
                    Some(workspace_id),
                    None,
                    "injection.theme",
                    "ENCODE_FAILED",
                    Some(format!("domain={domain} error={error}").as_str()),
                );
            }
        }
    }
}

/// 开发者模式开关变化后推送给所有顶层插件页面连接。
pub fn push_developer_mode_change(state: &CoreRuntime, enabled: bool) {
    let event = match EventName::parse(cogx_core::contract::PLUGIN_INTERNAL_DEVELOPER_EVENT) {
        Ok(value) => value,
        Err(_) => return,
    };
    let frame = match encode_push(&event, json!({ "enabled": enabled }), false, &[]) {
        Ok(value) => value,
        Err(error) => {
            state.logger().log_system(
                "warn",
                None,
                None,
                "injection.developer",
                "ENCODE_FAILED",
                Some(format!("encode developer mode failed: {error}").as_str()),
            );
            return;
        }
    };
    for connection in state.all_plugin_page_connections() {
        if state.connections().is_top_connection(connection) {
            state.send_frame(connection, frame.clone());
        }
    }
}

// 编码页面主题链接推送：plugin-api 收到后替换文档里的 link[name="cogx-theme"]。
fn encode_theme_links(links: &[String]) -> anyhow::Result<Vec<u8>> {
    let event = EventName::parse(cogx_core::contract::PLUGIN_INTERNAL_THEME_EVENT)?;
    encode_push(&event, json!({ "links": links }), false, &[])
}

// 收集某插件域的顶层页面连接。
fn top_connections_for_domain(state: &CoreRuntime, domain: &str) -> Vec<PageConnectionId> {
    state
        .plugin_page_connections_by_domain(domain)
        .into_iter()
        .filter(|connection| state.connections().is_top_connection(*connection))
        .collect()
}

// 向指定连接推送导航栏主题样式；主题为空或未声明 `meta.navbar` 时按需发送卸载帧。
fn push_navbar_theme_style(
    state: &CoreRuntime,
    connection_id: PageConnectionId,
    workspace_id: &WorkspaceId,
    clear_when_missing: bool,
) {
    let css = navbar_theme_css(state, workspace_id);
    if css.is_none() && !clear_when_missing {
        return;
    }
    match encode_navbar_theme(css.as_deref()) {
        Ok(frame) => {
            state.send_frame(connection_id, frame);
        }
        Err(error) => {
            state.logger().log_system(
                "warn",
                Some(workspace_id),
                None,
                "injection.navbar",
                "ENCODE_FAILED",
                Some(format!("encode navbar theme style failed: {error}").as_str()),
            );
        }
    }
}

/// 编码导航栏开关状态推送帧。
fn encode_navbar_state(enabled: bool) -> anyhow::Result<Vec<u8>> {
    let event = EventName::parse(cogx_core::contract::PLUGIN_INTERNAL_NAVBAR_EVENT)?;
    encode_push(&event, json!({ "enabled": enabled }), false, &[])
}

/// 编码导航栏主题样式推送帧：单帧携带 CSS 文本，`css` 为 null 表示卸载。
fn encode_navbar_theme(css: Option<&str>) -> anyhow::Result<Vec<u8>> {
    let event = EventName::parse(INJECT_EVENT)?;
    encode_push(
        &event,
        json!({ "target": NAVBAR_THEME_ID, "css": css }),
        false,
        &[],
    )
}

/// 编码 Weblet 文档级基础样式推送帧：替换页面里的 `<style data-cogx-base>`。
fn encode_document_css(css: &str) -> anyhow::Result<Vec<u8>> {
    let event = EventName::parse(INJECT_EVENT)?;
    encode_push(
        &event,
        json!({ "target": DOCUMENT_CSS_TARGET, "css": css }),
        false,
        &[],
    )
}

// 记录导航栏注入编码失败日志，调用方不向页面或插件传播错误。
fn log_navbar_encode_failure(
    state: &CoreRuntime,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    message: &str,
) {
    state.logger().log_system(
        "warn",
        Some(workspace_id),
        Some(plugin_id),
        "injection.navbar",
        "ENCODE_FAILED",
        Some(message),
    );
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::encode_document_css;
    use super::encode_navbar_state;
    use super::encode_navbar_theme;
    use cogx_core::contract::parse_frame_layout;

    // 覆盖：导航栏主题样式用单帧推送，css 为 null 表示卸载；开关状态帧保持独立事件。
    #[test]
    fn encodes_navbar_theme_and_state_frames() -> anyhow::Result<()> {
        let frame = encode_navbar_theme(Some("body{}"))?;
        let layout = parse_frame_layout(&frame)?;
        let header: serde_json::Value =
            serde_json::from_slice(&frame[layout.header_start..layout.header_end])?;
        assert_eq!(
            header["event"],
            cogx_core::contract::PLUGIN_INTERNAL_INJECT_EVENT
        );
        assert_eq!(header["data"]["target"], "navbar-theme");
        assert_eq!(header["data"]["css"], "body{}");
        assert_eq!(header["binary"], false);

        let unmount = encode_navbar_theme(None)?;
        let layout = parse_frame_layout(&unmount)?;
        let header: serde_json::Value =
            serde_json::from_slice(&unmount[layout.header_start..layout.header_end])?;
        assert_eq!(header["data"]["target"], "navbar-theme");
        assert_eq!(header["data"]["css"], serde_json::Value::Null);

        let document_frame = encode_document_css("::-webkit-scrollbar{width:10px}")?;
        let document_layout = parse_frame_layout(&document_frame)?;
        let document_header: serde_json::Value = serde_json::from_slice(
            &document_frame[document_layout.header_start..document_layout.header_end],
        )?;
        assert_eq!(document_header["data"]["target"], "document-css");
        assert_eq!(
            document_header["data"]["css"],
            "::-webkit-scrollbar{width:10px}"
        );

        let state_frame = encode_navbar_state(true)?;
        let state_layout = parse_frame_layout(&state_frame)?;
        let state_header: serde_json::Value = serde_json::from_slice(
            &state_frame[state_layout.header_start..state_layout.header_end],
        )?;
        assert_eq!(
            state_header["event"],
            cogx_core::contract::PLUGIN_INTERNAL_NAVBAR_EVENT
        );
        assert_eq!(state_header["data"]["enabled"], true);
        Ok(())
    }
}
