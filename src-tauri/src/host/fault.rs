//! 宿主故障弹窗 API：回传用户对插件故障的处理动作。

use std::sync::Arc;

use cogx_core::contract::PluginFaultAction;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// `fault.resolve` 入参：故障编号与处理动作。
#[derive(Debug, Deserialize)]
struct FaultResolveParams {
    /// 故障弹窗编号。
    fault_id: String,
    /// 处理动作：重启、终止或按误报忽略。
    action: PluginFaultAction,
}

/// 故障弹窗回传用户选择：仅处理仍挂起的故障编号。
pub(super) fn handle_fault_resolve(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: FaultResolveParams = parse_params(params, "fault.resolve")?;
    let resolved = state
        .core
        .resolve_plugin_fault(&parsed.fault_id, parsed.action)?;
    Ok(json!({ "resolved": resolved }))
}
