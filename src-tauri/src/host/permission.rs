// 宿主权限与配额 API：读取授权记录、按目录浏览、合并更新网络与目录权限、调整配额。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::WorkspaceAccess;
use cogx_core::contract::AuthRecord;
use cogx_core::contract::PermissionUpdateParams;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::quota_mb_to_bytes;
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
        .plugin_auth_snapshot(&workspace_id, &plugin_id)
        .unwrap_or_else(|| runtime.permissions.read_record(&plugin_id));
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
    let dirs = runtime.files.list_directories(&parsed.path)?;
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
        record = Some(set_permission_network(
            state,
            &workspace_id,
            &plugin_id,
            &network.host,
            network.allowed,
        )?);
    }
    if let Some(workspace) = workspace {
        record = Some(set_permission_workspace(
            state,
            &workspace_id,
            &plugin_id,
            &workspace.access,
            &workspace.path,
            workspace.allowed,
        )?);
    }
    if let Some(quota_mb) = quota_mb {
        let quota_mb = u32::try_from(quota_mb)
            .map_err(|_| CogxError::invalid_argument("quota_mb is out of range"))?;
        record = Some(set_permission_quota(
            state,
            &workspace_id,
            &plugin_id,
            quota_mb,
        )?);
    }
    let record = match record {
        Some(value) => value,
        None => read_permission_record(state, &workspace_id, &plugin_id)?,
    };
    Ok(json!({ "record": record }))
}

// 读取当前授权记录：优先内存快照，未运行时回退磁盘。
fn read_permission_record(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) -> anyhow::Result<AuthRecord> {
    let runtime = state.workspace_runtime(workspace_id)?;
    let record = state
        .plugin_auth_snapshot(workspace_id, plugin_id)
        .unwrap_or_else(|| runtime.permissions.read_record(plugin_id));
    Ok(record)
}

// 授予或撤回单个网络主机，持久化后广播权限变更。
fn set_permission_network(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    host: &str,
    allowed: bool,
) -> anyhow::Result<AuthRecord> {
    let runtime = state.workspace_runtime(workspace_id)?;
    let record = runtime.permissions.set_network(plugin_id, host, allowed)?;
    state.update_plugin_auth(workspace_id, plugin_id, record.clone());
    notify_permissions_changed(state, workspace_id, plugin_id);
    state.logger().log_system(
        "info",
        Some(workspace_id),
        Some(plugin_id),
        "plugin.permission",
        "NETWORK_UPDATED",
        Some(format!("host={host} allowed={allowed}").as_str()),
    );
    Ok(record)
}

// 授予或撤回目录访问范围，持久化后广播权限变更。
fn set_permission_workspace(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    access_text: &str,
    path: &str,
    allowed: bool,
) -> anyhow::Result<AuthRecord> {
    let access = WorkspaceAccess::parse(access_text)?;
    let runtime = state.workspace_runtime(workspace_id)?;
    let record = runtime
        .permissions
        .set_workspace_dir(plugin_id, access, path, allowed)?;
    state.update_plugin_auth(workspace_id, plugin_id, record.clone());
    notify_permissions_changed(state, workspace_id, plugin_id);
    state.logger().log_system(
        "info",
        Some(workspace_id),
        Some(plugin_id),
        "plugin.permission",
        "WORKSPACE_UPDATED",
        Some(
            format!(
                "access={} path={} allowed={}",
                access.as_str(),
                path,
                allowed
            )
            .as_str(),
        ),
    );
    Ok(record)
}

// 调整插件存储配额（MB），同步更新运行中的存储服务后广播权限变更。
fn set_permission_quota(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    quota_mb: u32,
) -> anyhow::Result<AuthRecord> {
    let runtime = state.workspace_runtime(workspace_id)?;
    let record = runtime.permissions.set_quota_mb(plugin_id, quota_mb)?;
    runtime
        .storage
        .set_quota(plugin_id, quota_mb_to_bytes(record.quota_mb));
    state.update_plugin_auth(workspace_id, plugin_id, record.clone());
    notify_permissions_changed(state, workspace_id, plugin_id);
    state.logger().log_system(
        "info",
        Some(workspace_id),
        Some(plugin_id),
        "plugin.permission",
        "QUOTA_UPDATED",
        Some(format!("quota_mb={quota_mb}").as_str()),
    );
    Ok(record)
}

// 通知宿主前端某插件的授权记录发生变化。
fn notify_permissions_changed(
    state: &ServerState,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
) {
    state.broadcast_host_event(
        "permissions-changed",
        json!({
            "workspace_id": workspace_id.as_str(),
            "plugin_id": plugin_id.as_str(),
        }),
    );
}
