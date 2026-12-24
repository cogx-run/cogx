// 宿主 API 公共入参解析：复用契约参数结构，统一把反序列化错误转成方法级参数错误。

use cogx_core::contract::PluginId;
use cogx_core::contract::PluginScopedParams;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::WorkspaceIdParams;
use serde_json::Value;

use super::parse_params;

/// 解析只带 workspace_id 的入参。
pub(super) fn parse_workspace_id(params: Value, method: &str) -> anyhow::Result<WorkspaceId> {
    let parsed: WorkspaceIdParams = parse_params(params, method)?;
    Ok(parsed.workspace_id)
}

/// 解析工作区短 ID 与插件标识。
pub(super) fn parse_workspace_plugin(
    params: Value,
    method: &str,
) -> anyhow::Result<(WorkspaceId, PluginId)> {
    let parsed: PluginScopedParams = parse_params(params, method)?;
    Ok((parsed.workspace_id, parsed.plugin_id))
}
