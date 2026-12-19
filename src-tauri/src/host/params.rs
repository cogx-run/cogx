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

impl WorkspacePluginParams {
    /// 把结构体里的原始字符串解析成工作区短 ID 与插件标识。
    pub(super) fn parse_ids(&self) -> anyhow::Result<(WorkspaceId, PluginId)> {
        parse_workspace_plugin_ids(&self.workspace_id, &self.plugin_id)
    }
}

/// 解析单个工作区短 ID 原始字符串。
pub(super) fn parse_workspace_id_value(raw: &str) -> anyhow::Result<WorkspaceId> {
    WorkspaceId::parse(raw)
}

/// 解析工作区与插件标识原始字符串。
pub(super) fn parse_workspace_plugin_ids(
    raw_workspace_id: &str,
    raw_plugin_id: &str,
) -> anyhow::Result<(WorkspaceId, PluginId)> {
    Ok((
        WorkspaceId::parse(raw_workspace_id)?,
        PluginId::parse(raw_plugin_id)?,
    ))
}

/// 解析只带 workspace_id 的入参并校验短 ID 格式。
pub(super) fn parse_workspace_id(params: Value, method: &str) -> anyhow::Result<WorkspaceId> {
    let parsed: WorkspaceParams = parse_params(params, method)?;
    parse_workspace_id_value(&parsed.workspace_id)
}

/// 解析工作区短 ID 与插件标识。
pub(super) fn parse_workspace_plugin(
    params: Value,
    method: &str,
) -> anyhow::Result<(WorkspaceId, PluginId)> {
    let parsed: WorkspacePluginParams = parse_params(params, method)?;
    parsed.parse_ids()
}
