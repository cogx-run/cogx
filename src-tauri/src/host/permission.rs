// 宿主权限与配额 API：读取授权记录、按目录浏览、逐条授予/撤回网络与目录权限、调整配额。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::WorkspaceAccess;
use cogx_core::contract::PermissionUpdateParams;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::quota_mb_to_bytes;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::params::WorkspaceParams;
use super::params::WorkspacePluginParams;
use super::params::parse_workspace_id_value;
use super::parse_params;
use crate::state::ServerState;

/// `permission.get` 入参。
#[derive(Debug, Deserialize)]
struct PermissionGetParams {
    #[serde(flatten)]
    target: WorkspacePluginParams,
}

/// `permission.set_network` 入参。
#[derive(Debug, Deserialize)]
struct PermissionNetworkParams {
    #[serde(flatten)]
    target: WorkspacePluginParams,
    /// 网络主机名。
    host: String,
    /// 是否放行。
    allowed: bool,
}

/// `permission.set_workspace` 入参。
#[derive(Debug, Deserialize)]
struct PermissionWorkspaceGrantParams {
    #[serde(flatten)]
    target: WorkspacePluginParams,
    /// 访问类型：`read` 或 `write`。
    access: String,
    /// 相对工作区根的目录路径；空串表示根目录。
    path: String,
    /// 是否授权。
    allowed: bool,
}

/// `permission.list_dirs` 入参。
#[derive(Debug, Deserialize)]
struct PermissionDirsParams {
    #[serde(flatten)]
    target: WorkspaceParams,
    /// 相对工作区根的目录路径；缺省或空串表示根目录。
    #[serde(default)]
    path: String,
}

/// `permission.set_quota` 入参。
#[derive(Debug, Deserialize)]
struct PermissionQuotaParams {
    #[serde(flatten)]
    target: WorkspacePluginParams,
    /// 新的存储配额（MB）。
    quota_mb: u32,
}

/// 读取插件的当前授权记录；未登记时返回默认记录。
pub(super) fn handle_permission_get(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionGetParams = parse_params(params, "permission.get")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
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
    let workspace_id = parse_workspace_id_value(&parsed.target.workspace_id)?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let dirs = runtime.files.list_directories(&parsed.path)?;
    Ok(json!({ "dirs": dirs }))
}

/// 合并更新授权：按补丁依次处理网络、目录与配额，返回最新授权记录。
pub(super) fn handle_permission_update(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionUpdateParams = parse_params(params, "permission.update")?;
    let mut record = None;
    if let Some(network) = parsed.network {
        let value = handle_permission_set_network(
            state,
            json!({
                "workspace_id": parsed.workspace_id.as_str(),
                "plugin_id": parsed.plugin_id.as_str(),
                "host": network.host,
                "allowed": network.allowed,
            }),
        )?;
        record = Some(value["record"].clone());
    }
    if let Some(workspace) = parsed.workspace {
        let value = handle_permission_set_workspace(
            state,
            json!({
                "workspace_id": parsed.workspace_id.as_str(),
                "plugin_id": parsed.plugin_id.as_str(),
                "access": workspace.access,
                "path": workspace.path,
                "allowed": workspace.allowed,
            }),
        )?;
        record = Some(value["record"].clone());
    }
    if let Some(quota_mb) = parsed.quota_mb {
        let quota_mb = u32::try_from(quota_mb)
            .map_err(|_| CogxError::invalid_argument("quota_mb is out of range"))?;
        let value = handle_permission_set_quota(
            state,
            json!({
                "workspace_id": parsed.workspace_id.as_str(),
                "plugin_id": parsed.plugin_id.as_str(),
                "quota_mb": quota_mb,
            }),
        )?;
        record = Some(value["record"].clone());
    }
    let record = match record {
        Some(value) => value,
        None => {
            let value = handle_permission_get(
                state,
                json!({
                    "workspace_id": parsed.workspace_id.as_str(),
                    "plugin_id": parsed.plugin_id.as_str(),
                }),
            )?;
            value["record"].clone()
        }
    };
    Ok(json!({ "record": record }))
}

/// 授予或撤回单个网络主机，持久化后广播权限变更。
pub(super) fn handle_permission_set_network(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionNetworkParams = parse_params(params, "permission.set_network")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let record = runtime
        .permissions
        .set_network(&plugin_id, &parsed.host, parsed.allowed)?;
    state.update_plugin_auth(&workspace_id, &plugin_id, record.clone());
    notify_permissions_changed(state, &workspace_id, &plugin_id);
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        Some(&plugin_id),
        "plugin.permission",
        "NETWORK_UPDATED",
        Some(format!("host={} allowed={}", parsed.host, parsed.allowed).as_str()),
    );
    Ok(json!({ "record": record }))
}

/// 授予或撤回目录访问范围，持久化后广播权限变更。
pub(super) fn handle_permission_set_workspace(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionWorkspaceGrantParams = parse_params(params, "permission.set_workspace")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
    let access = WorkspaceAccess::parse(&parsed.access)?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let record =
        runtime
            .permissions
            .set_workspace_dir(&plugin_id, access, &parsed.path, parsed.allowed)?;
    state.update_plugin_auth(&workspace_id, &plugin_id, record.clone());
    notify_permissions_changed(state, &workspace_id, &plugin_id);
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        Some(&plugin_id),
        "plugin.permission",
        "WORKSPACE_UPDATED",
        Some(
            format!(
                "access={} path={} allowed={}",
                parsed.access, parsed.path, parsed.allowed
            )
            .as_str(),
        ),
    );
    Ok(json!({ "record": record }))
}

/// 调整插件存储配额（MB），同步更新运行中的存储服务后广播权限变更。
pub(super) fn handle_permission_set_quota(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PermissionQuotaParams = parse_params(params, "permission.set_quota")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
    let runtime = state.workspace_runtime(&workspace_id)?;
    let record = runtime
        .permissions
        .set_quota_mb(&plugin_id, parsed.quota_mb)?;
    runtime
        .storage
        .set_quota(&plugin_id, quota_mb_to_bytes(record.quota_mb));
    state.update_plugin_auth(&workspace_id, &plugin_id, record.clone());
    notify_permissions_changed(state, &workspace_id, &plugin_id);
    state.logger().log_system(
        "info",
        Some(&workspace_id),
        Some(&plugin_id),
        "plugin.permission",
        "QUOTA_UPDATED",
        Some(format!("quota_mb={}", parsed.quota_mb).as_str()),
    );
    Ok(json!({ "record": record }))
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
