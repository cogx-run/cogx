// 宿主挂载源 API：登记本地目录、列出/重扫/移除挂载源，并联动刷新已打开工作区。

use std::path::Path;
use std::sync::Arc;

use cogx_core::contract::SourceId;
use cogx_core::time::now_unix_ms;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// `source.mount_register` 入参。
#[derive(Debug, Deserialize)]
struct MountRegisterParams {
    path: String,
}

/// `source.mount_rescan` / `source.mount_remove` 入参。
#[derive(Debug, Deserialize)]
struct MountSourceParams {
    source_id: String,
}

/// 列出全部挂载源及其当前扫描到的插件。
pub(super) fn handle_source_mount_list(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let sources = state.mount_sources().list();
    Ok(json!({ "sources": sources }))
}

/// 登记本地目录为挂载源：原路径扫描，不写入挂载目录。
pub(super) fn handle_source_mount_register(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: MountRegisterParams = parse_params(params, "source.mount_register")?;
    let trimmed = parsed.path.trim();
    if trimmed.is_empty() {
        return Err(cogx_core::CogxError::invalid_argument("mount path must not be empty").into());
    }
    let source = state
        .mount_sources()
        .register(Path::new(trimmed), now_unix_ms())?;
    state.logger().log_system(
        "info",
        None,
        None,
        "source.mount",
        "REGISTERED",
        Some(
            format!(
                "source={} path={} plugins={}",
                source.source_id.as_str(),
                source.path,
                source.plugins.len()
            )
            .as_str(),
        ),
    );
    state.rescan_open_workspaces();
    Ok(json!({ "source": source }))
}

/// 重新扫描指定挂载源并刷新工作区插件列表。
pub(super) fn handle_source_mount_rescan(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: MountSourceParams = parse_params(params, "source.mount_rescan")?;
    let source_id = SourceId::parse(&parsed.source_id)?;
    let source = state.mount_sources().rescan(&source_id, now_unix_ms())?;
    state.logger().log_system(
        "info",
        None,
        None,
        "source.mount",
        "RESCANNED",
        Some(
            format!(
                "source={} plugins={}",
                source.source_id.as_str(),
                source.plugins.len()
            )
            .as_str(),
        ),
    );
    state.rescan_open_workspaces();
    Ok(json!({ "source": source }))
}

/// 移除挂载源登记：只删登记并结束该来源的运行实例，不动挂载目录与工作区数据。
pub(super) fn handle_source_mount_remove(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: MountSourceParams = parse_params(params, "source.mount_remove")?;
    let source_id = SourceId::parse(&parsed.source_id)?;
    let removed = state.mount_sources().remove(&source_id)?;
    if removed {
        state.logger().log_system(
            "info",
            None,
            None,
            "source.mount",
            "REMOVED",
            Some(format!("source={}", source_id.as_str()).as_str()),
        );
        state.terminate_instances_for_source(&source_id);
        state.rescan_open_workspaces();
    }
    Ok(json!({ "removed": removed }))
}
