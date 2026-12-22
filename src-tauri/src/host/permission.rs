// 宿主权限与配额 API：读取授权记录、按目录浏览、合并更新网络与目录权限、调整配额。
//
// 业务编排（落盘、快照同步、广播、审计）统一在 CoreRuntime 完成，这里只做参数解析与结果包装。

use std::sync::Arc;

use cogx_core::contract::AuthRecord;
use cogx_core::contract::PermissionUpdateParams;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::params::WorkspaceParams;
use super::params::parse_workspace_plugin;
use super::parse_params;
use crate::state::ServerState;

/// `permission.list_dirs` 入参。
#[derive(Debug, Deserialize)]
struct PermissionDirsParams {
    #[serde(flatten)]
    target: WorkspaceParams,
    /// 相对工作区根的目录路径；缺省或空串表示根目录。
    #[serde(default)]
    path: String,
}

/// 读取插件的当前授权记录；未登记时返回默认记录。
pub(super) fn handle_permission_get(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "permission.get")?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let record = state
        .core
        .read_permission_record(&workspace_id, &plugin_id)?;
    // 插件源码存在时附带作者声明的权限清单，供控制中心按条展示与勾选。
    let declared = runtime
        .scanned_plugin(&plugin_id)
        .map(|plugin| plugin.meta.permissions);
    Ok(json!({ "record": record, "declared": declared }))
}

/// 列出工作区内指定目录的直接子目录，供授权面板按目录勾选。
pub(super) fn handle_permission_list_dirs(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionDirsParams = parse_params(params, "permission.list_dirs")?;
    let runtime = state.workspace_runtime(&parsed.target.workspace_id)?;
    let dirs = runtime.files().list_directories(&parsed.path)?;
    Ok(json!({ "dirs": dirs }))
}

/// 合并更新授权：按补丁依次处理网络、目录与配额，返回最新授权记录。
pub(super) fn handle_permission_update(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionUpdateParams = parse_params(params, "permission.update")?;
    let PermissionUpdateParams {
        workspace_id,
        plugin_id,
        network,
        workspace,
        quota_mb,
    } = parsed;
    let mut record: Option<AuthRecord> = None;
    if let Some(network) = network {
        record = Some(state.core.set_permission_network(
            &workspace_id,
            &plugin_id,
            &network.host,
            network.allowed,
        )?);
    }
    if let Some(workspace) = workspace {
        record = Some(state.core.set_permission_workspace(
            &workspace_id,
            &plugin_id,
            &workspace.access,
            &workspace.path,
            workspace.allowed,
        )?);
    }
    if let Some(quota_mb) = quota_mb {
        let quota_mb = cogx_core::runtime::state::CoreRuntime::parse_quota_mb(quota_mb)?;
        record = Some(
            state
                .core
                .set_permission_quota(&workspace_id, &plugin_id, quota_mb)?,
        );
    }
    let record = match record {
        Some(value) => value,
        None => state
            .core
            .read_permission_record(&workspace_id, &plugin_id)?,
    };
    Ok(json!({ "record": record }))
}
