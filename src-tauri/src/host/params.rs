// 宿主 API 公共入参结构：工作区与插件定位参数统一解析。

use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde_json::Value;

use super::parse_params;

/// 只携带工作区短 ID 的入参。
#[derive(Debug, Deserialize)]
pub(super) struct WorkspaceParams {
    /// 目标工作区短 ID。
    pub workspace_id: String,
}

/// 携带工作区与插件标识的入参。
#[derive(Debug, Deserialize)]
pub(super) struct WorkspacePluginParams {
    /// 目标工作区短 ID。
    pub workspace_id: String,
    /// 插件标识 `<source>.<plugin-name>`。
    pub plugin_id: String,
}

/// 解析只带 workspace_id 的入参并校验短 ID 格式。
pub(super) fn parse_workspace_id(params: Value, method: &str) -> anyhow::Result<WorkspaceId> {
    let parsed: WorkspaceParams = parse_params(params, method)?;
    WorkspaceId::parse(&parsed.workspace_id)
}

/// 解析工作区短 ID 与插件标识。
pub(super) fn parse_workspace_plugin(
    params: Value,
    method: &str,
) -> anyhow::Result<(WorkspaceId, PluginId)> {
    let parsed: WorkspacePluginParams = parse_params(params, method)?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugin_id = PluginId::parse(&parsed.plugin_id)?;
    Ok((workspace_id, plugin_id))
}
