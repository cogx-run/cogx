// 宿主分屏预设 API：列表、详情、保存、删除、打开与槽位占位确认重启。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::PresetSetParams;
use cogx_core::contract::PresetSlotParams;
use cogx_core::contract::PresetTargetParams;
use cogx_core::contract::WorkspaceIdParams;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// 列出工作区分屏预设。
pub(super) fn handle_preset_list(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "preset.list")?;
    let presets = state.list_presets(&parsed.workspace_id)?;
    Ok(json!({ "presets": presets }))
}

/// 读取单个分屏预设。
pub(super) fn handle_preset_detail(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetTargetParams = parse_params(params, "preset.detail")?;
    let presets = state.list_presets(&parsed.workspace_id)?;
    for preset in presets {
        if preset.preset_id == parsed.preset_id {
            return Ok(json!({ "preset": preset }));
        }
    }
    Err(CogxError::not_found("preset not found").into())
}

/// 新建或更新分屏预设。
pub(super) fn handle_preset_set(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: PresetSetParams = parse_params(params, "preset.set")?;
    let preset = state.save_preset(&parsed.workspace_id, parsed.preset)?;
    Ok(json!({ "preset": preset }))
}

/// 删除分屏预设。
pub(super) fn handle_preset_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetTargetParams = parse_params(params, "preset.delete")?;
    let removed = state
        .core
        .delete_preset(&parsed.workspace_id, &parsed.preset_id)?;
    Ok(json!({ "removed": removed }))
}

/// 打开或聚焦分屏预设。
pub(super) fn handle_preset_open(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: PresetTargetParams = parse_params(params, "preset.open")?;
    let preset = state
        .core
        .open_preset(&parsed.workspace_id, &parsed.preset_id)?;
    Ok(json!({ "preset": preset }))
}

/// 槽位占位页【在此处重新打开】：已运行则先弹确认窗，确认后保留令牌重启到该槽位。
pub(super) async fn handle_preset_reopen_slot(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetSlotParams = parse_params(params, "preset.reopen_slot")?;
    state
        .core
        .reopen_preset_slot(&parsed.workspace_id, &parsed.preset_id, &parsed.plugin_id)
        .await?;
    Ok(json!({ "ok": true }))
}
