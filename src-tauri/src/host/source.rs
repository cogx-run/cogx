// 宿主挂载源 API：登记本地目录、列出/重扫/移除挂载源，并联动刷新已打开工作区。

use std::path::Path;
use std::sync::Arc;

use cogx_core::contract::MountSourceListResult;
use cogx_core::contract::MountSourceResult;
use cogx_core::contract::RemovedResult;
use cogx_core::contract::SourceMountIdParams;
use cogx_core::contract::SourceMountRegisterParams;
use cogx_core::time::now_unix_ms;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 列出全部挂载源及其当前扫描到的插件。
pub(super) async fn handle_source_mount_list(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let sources = state.mount_sources().list();
    result_value(MountSourceListResult { sources })
}

/// 登记本地目录为挂载源：原路径扫描，不写入挂载目录。
pub(super) async fn handle_source_mount_register(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceMountRegisterParams = parse_params(params, "source.mount.register")?;
    let trimmed = parsed.path.trim().to_string();
    if trimmed.is_empty() {
        return Err(cogx_core::CogxError::invalid_argument("mount path must not be empty").into());
    }
    let source = state
        .core
        .call(move |core| {
            let source = core
                .mount_sources()
                .register(Path::new(&trimmed), now_unix_ms())?;
            core.rescan_open_workspaces();
            Ok::<_, anyhow::Error>(source)
        })
        .await??;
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
    result_value(MountSourceResult { source })
}

/// 重新扫描指定挂载源并刷新工作区插件列表。
pub(super) async fn handle_source_mount_rescan(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceMountIdParams = parse_params(params, "source.mount.rescan")?;
    let source_id = parsed.source_id;
    let source = state
        .core
        .call(move |core| {
            let source = core.mount_sources().rescan(&source_id, now_unix_ms())?;
            core.rescan_open_workspaces();
            Ok::<_, anyhow::Error>(source)
        })
        .await??;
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
    result_value(MountSourceResult { source })
}

/// 移除挂载源登记：只删登记并结束该来源的运行实例，不动挂载目录与工作区数据。
pub(super) async fn handle_source_mount_remove(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SourceMountIdParams = parse_params(params, "source.mount.remove")?;
    let source_id_text = parsed.source_id.as_str().to_string();
    let source_id = parsed.source_id;
    let removed = state
        .core
        .call(move |core| {
            let removed = core.mount_sources().remove(&source_id)?;
            if removed {
                core.terminate_instances_for_source(&source_id);
                core.rescan_open_workspaces();
            }
            Ok::<_, anyhow::Error>(removed)
        })
        .await??;
    if removed {
        state.logger().log_system(
            "info",
            None,
            None,
            "source.mount",
            "REMOVED",
            Some(format!("source={source_id_text}").as_str()),
        );
    }
    result_value(RemovedResult { removed })
}
