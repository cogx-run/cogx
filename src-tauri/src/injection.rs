//! 页面注入通道的宿主实现：扫描内置注入包、按插件状态组装并推送 `_cogx_inject` 帧。
//!
//! 复用双向二进制通信线路的 WS / IPC 推送帧，不另建连接；帧本身不逐帧携带令牌，
//! 只发往已通过令牌认证并登记到实例的页面连接。插件不能发送也不能订阅 `_cogx_*`。
//! 帧顺序固定为 `begin`、若干 `file`、`commit`；卸载只发 `unmount`。
//! 注入加载或编码失败只记日志，不影响插件页面的正常 ready 流程。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use cogx_core::contract::EventName;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMeta;
use cogx_core::contract::PushFrame;
use cogx_core::contract::WorkspaceId;
use cogx_core::file::is_hidden_name;
use cogx_core::injection::INJECT_EVENT;
use cogx_core::injection::InjectPackage;
use cogx_core::injection::ScriptMode;
use cogx_core::injection::load_inject_package;
use cogx_core::plugin::is_inject_package_name;
use cogx_core::plugin_domain;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;

/// 内置导航栏注入项标识。
pub(crate) const NAVBAR_ID: &str = "navbar";

/// Weblet 自身 `index.html` 内容的注入项标识。
pub(crate) const WEBLET_CONTENT_ID: &str = "weblet-content";

/// 计算导航栏有效开关：用户覆盖优先，其次 Weblet 默认开启，一般插件按 `meta.navbar`。
pub(crate) fn effective_navbar_enabled(
    state: &ServerState,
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

/// 页面 `internal.ready` 后推送当前生效的注入包：内置注入项在前，Weblet 内容包在后。
pub(crate) fn push_injections_for_ready(
    state: &ServerState,
    connection_id: PageConnectionId,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    domain: &str,
) {
    let asset = {
        let assets = match state.plugin_assets.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        assets.get(domain).cloned()
    };
    let Some(asset) = asset else {
        return;
    };
    let navbar_enabled = effective_navbar_enabled(state, workspace_id, plugin_id, &asset.meta);
    for (id, directory) in built_in_inject_items(&state.built_in_root) {
        if id == NAVBAR_ID && !navbar_enabled {
            continue;
        }
        match load_inject_package(&id, &directory, ScriptMode::Host) {
            Ok(package) => {
                push_package(state, connection_id, workspace_id, plugin_id, &package);
            }
            Err(error) => log_inject_failure(
                state,
                workspace_id,
                plugin_id,
                &format!("load built-in inject package {id} failed: {error}"),
            ),
        }
    }
    if asset.meta.weblet.is_some() {
        match load_inject_package(WEBLET_CONTENT_ID, &asset.directory, ScriptMode::Page) {
            Ok(package) => {
                push_package(state, connection_id, workspace_id, plugin_id, &package);
            }
            Err(error) => log_inject_failure(
                state,
                workspace_id,
                plugin_id,
                &format!("load weblet content package failed: {error}"),
            ),
        }
    }
}

/// 导航栏开关变化后向运行实例的全部页面连接即时推送挂载或卸载。
pub(crate) fn push_navbar_change(
    state: &ServerState,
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
    let connections = {
        let tokens = match state.tokens.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match tokens.lookup_by_domain(&domain) {
            Some(instance) => instance.page_connections,
            None => Vec::new(),
        }
    };
    if connections.is_empty() {
        return;
    }
    let frames = if enabled {
        let items = built_in_inject_items(&state.built_in_root);
        let found = items
            .into_iter()
            .find(|(id, _)| id == NAVBAR_ID)
            .map(|(_, directory)| directory);
        let Some(directory) = found else {
            log_inject_failure(
                state,
                workspace_id,
                plugin_id,
                "built-in navbar package missing",
            );
            return;
        };
        match load_inject_package(NAVBAR_ID, &directory, ScriptMode::Host) {
            Ok(package) => match encode_package_frames(&package) {
                Ok(frames) => frames,
                Err(error) => {
                    log_inject_failure(
                        state,
                        workspace_id,
                        plugin_id,
                        &format!("encode navbar package failed: {error}"),
                    );
                    return;
                }
            },
            Err(error) => {
                log_inject_failure(
                    state,
                    workspace_id,
                    plugin_id,
                    &format!("load navbar package failed: {error}"),
                );
                return;
            }
        }
    } else {
        match encode_unmount_frames(NAVBAR_ID) {
            Ok(frames) => frames,
            Err(error) => {
                log_inject_failure(
                    state,
                    workspace_id,
                    plugin_id,
                    &format!("encode navbar unmount failed: {error}"),
                );
                return;
            }
        }
    };
    for connection in connections {
        for frame in &frames {
            state.send_frame(connection, frame.clone());
        }
    }
}

// 把一个注入包的全部帧投递到指定连接；编码失败只记日志。
fn push_package(
    state: &ServerState,
    connection_id: PageConnectionId,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    package: &InjectPackage,
) {
    let frames = match encode_package_frames(package) {
        Ok(value) => value,
        Err(error) => {
            log_inject_failure(
                state,
                workspace_id,
                plugin_id,
                &format!("encode inject package {} failed: {error}", package.id),
            );
            return;
        }
    };
    for frame in frames {
        state.send_frame(connection_id, frame);
    }
}

// 编码完整注入包：begin、逐文件 file、commit；先全部编码再发送，避免半套帧留在页面暂存区。
fn encode_package_frames(package: &InjectPackage) -> anyhow::Result<Vec<Vec<u8>>> {
    let event = EventName::parse(INJECT_EVENT)?;
    let mut frames: Vec<Vec<u8>> = Vec::new();
    frames.push(encode_push_frame(
        &event,
        json!({ "action": "begin", "id": package.id, "shadow": package.shadow }),
        false,
        &[],
    )?);
    for file in &package.files {
        let mut header = Map::new();
        header.insert("action".to_string(), Value::String("file".to_string()));
        header.insert("id".to_string(), Value::String(package.id.clone()));
        header.insert("path".to_string(), Value::String(file.path.clone()));
        header.insert(
            "media_type".to_string(),
            Value::String(file.media_type.clone()),
        );
        header.insert(
            "role".to_string(),
            Value::String(file.role.as_str().to_string()),
        );
        if let Some(mode) = file.script_mode {
            header.insert(
                "script_mode".to_string(),
                Value::String(mode.as_str().to_string()),
            );
        }
        header.insert("order".to_string(), json!(file.order));
        frames.push(encode_push_frame(
            &event,
            Value::Object(header),
            true,
            &file.bytes,
        )?);
    }
    frames.push(encode_push_frame(
        &event,
        json!({ "action": "commit", "id": package.id }),
        false,
        &[],
    )?);
    Ok(frames)
}

// 编码卸载帧：只发一条 unmount。
fn encode_unmount_frames(id: &str) -> anyhow::Result<Vec<Vec<u8>>> {
    let event = EventName::parse(INJECT_EVENT)?;
    Ok(vec![encode_push_frame(
        &event,
        json!({ "action": "unmount", "id": id }),
        false,
        &[],
    )?])
}

// 构造一条宿主推送帧并编码成二进制。
fn encode_push_frame(
    event: &EventName,
    data: Value,
    binary: bool,
    payload: &[u8],
) -> anyhow::Result<Vec<u8>> {
    let frame = PushFrame {
        event: event.clone(),
        sender: None,
        data,
        binary,
    };
    frame.encode_frame(payload)
}

// 扫描内置注入包：`built-in/_inject*/` 下的每个直接子目录都是一个注入项。
fn built_in_inject_items(root: &Path) -> Vec<(String, PathBuf)> {
    let mut items: BTreeMap<String, PathBuf> = BTreeMap::new();
    let entries = match fs::read_dir(root) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let mut containers: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let file_type = match entry.file_type() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !file_type.is_dir() {
            continue;
        }
        let name = match entry.file_name().into_string() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if is_hidden_name(&name) || !is_inject_package_name(&name) {
            continue;
        }
        containers.push(entry.path());
    }
    containers.sort();
    for container in containers {
        let children = match fs::read_dir(&container) {
            Ok(value) => value,
            Err(_) => continue,
        };
        for child in children {
            let child = match child {
                Ok(value) => value,
                Err(_) => continue,
            };
            let file_type = match child.file_type() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if !file_type.is_dir() {
                continue;
            }
            let id = match child.file_name().into_string() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if is_hidden_name(&id) {
                continue;
            }
            items.entry(id).or_insert_with(|| child.path());
        }
    }
    items.into_iter().collect()
}

// 记录注入失败日志，调用方不向页面或插件传播错误。
fn log_inject_failure(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    message: &str,
) {
    state.logger.log_system(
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
    use super::built_in_inject_items;
    use super::encode_package_frames;
    use super::encode_unmount_frames;
    use crate::test_support::create_temp_root;
    use cogx_core::contract::parse_frame_layout;
    use cogx_core::injection::InjectFile;
    use cogx_core::injection::InjectPackage;
    use cogx_core::injection::InjectRole;
    use cogx_core::injection::ScriptMode;

    // 覆盖：内置注入扫描只识别 `_inject*` 下的直接子目录，并按标识排序。
    #[test]
    fn scans_built_in_inject_items() -> anyhow::Result<()> {
        let root = create_temp_root("host-inject")?;
        std::fs::create_dir_all(root.join("_inject").join("navbar"))?;
        std::fs::create_dir_all(root.join("_inject-theme").join("dark"))?;
        std::fs::create_dir_all(root.join("plain").join("nope"))?;
        let items = built_in_inject_items(&root);
        let ids: Vec<&str> = items.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, vec!["dark", "navbar"]);
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：注入包按 begin、逐文件 file、commit 编码，文件帧带原始载荷与脚本模式。
    #[test]
    fn encodes_begin_file_commit_and_unmount_frames() -> anyhow::Result<()> {
        let package = InjectPackage {
            id: "navbar".to_string(),
            shadow: true,
            files: vec![
                InjectFile {
                    path: "navbar.css".to_string(),
                    media_type: "text/css".to_string(),
                    role: InjectRole::Style,
                    script_mode: None,
                    order: 1,
                    bytes: b"body{}".to_vec(),
                },
                InjectFile {
                    path: "navbar.js".to_string(),
                    media_type: "text/javascript".to_string(),
                    role: InjectRole::Script,
                    script_mode: Some(ScriptMode::Host),
                    order: 2,
                    bytes: b"ctx.onCleanup(function(){});".to_vec(),
                },
            ],
        };
        let frames = encode_package_frames(&package)?;
        assert_eq!(frames.len(), 4);
        let first = parse_frame_layout(&frames[0])?;
        let first_header: serde_json::Value =
            serde_json::from_slice(&frames[0][first.header_start..first.header_end])?;
        assert_eq!(first_header["event"], "_cogx_inject");
        assert_eq!(first_header["data"]["action"], "begin");
        assert_eq!(first_header["data"]["id"], "navbar");
        assert_eq!(first_header["data"]["shadow"], true);

        let file = parse_frame_layout(&frames[1])?;
        let file_header: serde_json::Value =
            serde_json::from_slice(&frames[1][file.header_start..file.header_end])?;
        assert_eq!(file_header["binary"], true);
        assert_eq!(file_header["data"]["role"], "style");
        assert!(file_header["data"].get("script_mode").is_none());
        assert_eq!(&frames[1][file.payload_start..], b"body{}");

        let script = parse_frame_layout(&frames[2])?;
        let script_header: serde_json::Value =
            serde_json::from_slice(&frames[2][script.header_start..script.header_end])?;
        assert_eq!(script_header["data"]["script_mode"], "host");
        assert_eq!(
            &frames[2][script.payload_start..],
            b"ctx.onCleanup(function(){});"
        );

        let commit = parse_frame_layout(&frames[3])?;
        let commit_header: serde_json::Value =
            serde_json::from_slice(&frames[3][commit.header_start..commit.header_end])?;
        assert_eq!(commit_header["data"]["action"], "commit");

        let unmount = encode_unmount_frames("navbar")?;
        assert_eq!(unmount.len(), 1);
        let layout = parse_frame_layout(&unmount[0])?;
        let header: serde_json::Value =
            serde_json::from_slice(&unmount[0][layout.header_start..layout.header_end])?;
        assert_eq!(header["data"]["action"], "unmount");
        assert_eq!(header["data"]["id"], "navbar");
        Ok(())
    }
}
