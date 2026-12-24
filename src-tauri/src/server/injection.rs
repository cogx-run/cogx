//! 页面注入通道的宿主实现：仅保留样式注入（navbar 主题皮肤），不再推送模板与脚本。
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
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::push::encode_push;
use super::theme::navbar_theme_css;

/// 导航栏主题样式注入项标识。
pub const NAVBAR_THEME_ID: &str = "navbar-theme";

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
    let state_frames = match encode_navbar_state(enabled) {
        Ok(frames) => frames,
        Err(error) => {
            log_inject_failure(
                state,
                workspace_id,
                plugin_id,
                &format!("encode navbar state failed: {error}"),
            );
            return;
        }
    };
    for connection in &connections {
        for frame in &state_frames {
            state.send_frame(*connection, frame.clone());
        }
    }
    if enabled {
        for connection in connections {
            push_navbar_theme_style(state, connection, workspace_id, false);
        }
    }
}

/// 主题切换后向对应工作区的全部插件顶层页面推送最新 navbar 样式与页面主题链接。
pub fn push_theme_change(state: &CoreRuntime, workspace_id: Option<&WorkspaceId>) {
    let Some(workspace_id) = workspace_id else {
        return;
    };
    let targets: Vec<(PageConnectionId, String, bool)> = {
        let tokens = state
            .tokens()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut list: Vec<(PageConnectionId, String, bool)> = Vec::new();
        for entry in tokens.plugin_instances() {
            if entry.workspace_id.as_ref() != Some(workspace_id) {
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
            for connection in entry.page_connections {
                if state.connections().is_top_connection(connection) {
                    list.push((connection, domain.clone(), is_weblet));
                }
            }
        }
        list
    };
    for (connection, domain, is_weblet) in targets {
        push_navbar_theme_style(state, connection, workspace_id, true);
        if is_weblet {
            continue;
        }
        let links = super::theme::plugin_theme_links(state, &domain, workspace_id);
        if let Ok(frame) = encode_theme_links(&links) {
            state.send_frame(connection, frame);
        }
    }
}

// 编码页面主题链接推送：plugin-api 收到后替换文档里的 link[name="cogx-theme"]。
fn encode_theme_links(links: &[String]) -> anyhow::Result<Vec<u8>> {
    let event = EventName::parse("_cogx_theme")?;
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

// 向指定连接推送 navbar 主题样式；主题为空或未声明 navbar 时发送 unmount 清掉旧样式。
fn push_navbar_theme_style(
    state: &CoreRuntime,
    connection_id: PageConnectionId,
    workspace_id: &WorkspaceId,
    clear_when_missing: bool,
) {
    let frames = match navbar_theme_css(state, workspace_id) {
        Some(css) => match encode_style_package_frames(NAVBAR_THEME_ID, &css) {
            Ok(value) => value,
            Err(error) => {
                state.logger().log_system(
                    "warn",
                    Some(workspace_id),
                    None,
                    "injection.package",
                    "ENCODE_FAILED",
                    Some(format!("encode navbar theme style failed: {error}").as_str()),
                );
                return;
            }
        },
        None => {
            if !clear_when_missing {
                return;
            }
            match encode_unmount_frames(NAVBAR_THEME_ID) {
                Ok(value) => value,
                Err(error) => {
                    state.logger().log_system(
                        "warn",
                        Some(workspace_id),
                        None,
                        "injection.package",
                        "ENCODE_FAILED",
                        Some(format!("encode navbar theme unmount failed: {error}").as_str()),
                    );
                    return;
                }
            }
        }
    };
    for frame in frames {
        state.send_frame(connection_id, frame);
    }
}

/// 编码导航栏开关状态推送帧。
fn encode_navbar_state(enabled: bool) -> anyhow::Result<Vec<Vec<u8>>> {
    let event = EventName::parse("_cogx_navbar")?;
    Ok(vec![encode_push(
        &event,
        json!({ "enabled": enabled }),
        false,
        &[],
    )?])
}

/// 编码仅含单个样式文件的注入包帧：begin、file、commit。
fn encode_style_package_frames(id: &str, css: &str) -> anyhow::Result<Vec<Vec<u8>>> {
    let event = EventName::parse(INJECT_EVENT)?;
    let mut frames: Vec<Vec<u8>> = Vec::new();
    frames.push(encode_push(
        &event,
        json!({ "action": "begin", "id": id, "shadow": true }),
        false,
        &[],
    )?);
    let mut header = Map::new();
    header.insert("action".to_string(), Value::String("file".to_string()));
    header.insert("id".to_string(), Value::String(id.to_string()));
    header.insert("path".to_string(), Value::String("navbar.css".to_string()));
    header.insert(
        "media_type".to_string(),
        Value::String("text/css".to_string()),
    );
    header.insert("role".to_string(), Value::String("style".to_string()));
    header.insert("order".to_string(), json!(1));
    frames.push(encode_push(
        &event,
        Value::Object(header),
        true,
        css.as_bytes(),
    )?);
    frames.push(encode_push(
        &event,
        json!({ "action": "commit", "id": id }),
        false,
        &[],
    )?);
    Ok(frames)
}

// 编码卸载帧：只发一条 unmount。
fn encode_unmount_frames(id: &str) -> anyhow::Result<Vec<Vec<u8>>> {
    let event = EventName::parse(INJECT_EVENT)?;
    Ok(vec![encode_push(
        &event,
        json!({ "action": "unmount", "id": id }),
        false,
        &[],
    )?])
}

// 记录注入失败日志，调用方不向页面或插件传播错误。
fn log_inject_failure(
    state: &CoreRuntime,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    message: &str,
) {
    state.logger().log_system(
        "warn",
        Some(workspace_id),
        Some(plugin_id),
        "injection.package",
        "LOAD_FAILED",
        Some(message),
    );
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::encode_navbar_state;
    use super::encode_style_package_frames;
    use super::encode_unmount_frames;
    use cogx_core::contract::parse_frame_layout;

    // 覆盖：样式注入包按 begin、file、commit 编码，文件帧带原始载荷。
    #[test]
    fn encodes_style_package_and_unmount_frames() -> anyhow::Result<()> {
        let frames = encode_style_package_frames("navbar-theme", "body{}")?;
        assert_eq!(frames.len(), 3);
        let first = parse_frame_layout(&frames[0])?;
        let first_header: serde_json::Value =
            serde_json::from_slice(&frames[0][first.header_start..first.header_end])?;
        assert_eq!(first_header["event"], "_cogx_inject");
        assert_eq!(first_header["data"]["action"], "begin");
        assert_eq!(first_header["data"]["id"], "navbar-theme");
        assert_eq!(first_header["data"]["shadow"], true);

        let file = parse_frame_layout(&frames[1])?;
        let file_header: serde_json::Value =
            serde_json::from_slice(&frames[1][file.header_start..file.header_end])?;
        assert_eq!(file_header["binary"], true);
        assert_eq!(file_header["data"]["role"], "style");
        assert_eq!(&frames[1][file.payload_start..], b"body{}");

        let commit = parse_frame_layout(&frames[2])?;
        let commit_header: serde_json::Value =
            serde_json::from_slice(&frames[2][commit.header_start..commit.header_end])?;
        assert_eq!(commit_header["data"]["action"], "commit");

        let unmount = encode_unmount_frames("navbar-theme")?;
        assert_eq!(unmount.len(), 1);
        let layout = parse_frame_layout(&unmount[0])?;
        let header: serde_json::Value =
            serde_json::from_slice(&unmount[0][layout.header_start..layout.header_end])?;
        assert_eq!(header["data"]["action"], "unmount");
        assert_eq!(header["data"]["id"], "navbar-theme");

        let state_frames = encode_navbar_state(true)?;
        let state_layout = parse_frame_layout(&state_frames[0])?;
        let state_header: serde_json::Value = serde_json::from_slice(
            &state_frames[0][state_layout.header_start..state_layout.header_end],
        )?;
        assert_eq!(state_header["event"], "_cogx_navbar");
        assert_eq!(state_header["data"]["enabled"], true);
        Ok(())
    }
}
