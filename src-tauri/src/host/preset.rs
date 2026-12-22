// 宿主分屏预设 API：列表、保存、删除、打开与槽位占位确认重启。

use std::sync::Arc;

use cogx_core::contract::PluginId;
use cogx_core::contract::PresetId;
use cogx_core::contract::PresetInput;
use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// 只携带工作区短 ID 的入参。
#[derive(Debug, Deserialize)]
struct PresetWorkspaceParams {
    workspace_id: String,
}

/// `preset.save` 入参：目标工作区与完整预设输入。
#[derive(Debug, Deserialize)]
struct PresetSaveParams {
    workspace_id: String,
    preset: PresetInput,
}

/// 定位单个分屏预设的入参。
#[derive(Debug, Deserialize)]
struct PresetTargetParams {
    workspace_id: String,
    preset_id: PresetId,
}

/// `preset.reopen_slot` 入参：目标工作区、预设与槽位插件。
#[derive(Debug, Deserialize)]
struct PresetSlotParams {
    workspace_id: String,
    preset_id: PresetId,
    plugin_id: PluginId,
}

/// 列出工作区分屏预设。
pub(super) fn handle_preset_list(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: PresetWorkspaceParams = parse_params(params, "preset.list")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let presets = state.list_presets(&workspace_id)?;
    Ok(json!({ "presets": presets }))
}

/// 新建或更新分屏预设。
pub(super) fn handle_preset_save(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: PresetSaveParams = parse_params(params, "preset.save")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let preset = state.save_preset(&workspace_id, parsed.preset)?;
    Ok(json!({ "preset": preset }))
}

/// 删除分屏预设。
pub(super) fn handle_preset_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetTargetParams = parse_params(params, "preset.delete")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let removed = state.core.delete_preset(&workspace_id, &parsed.preset_id)?;
    Ok(json!({ "removed": removed }))
}

/// 打开或聚焦分屏预设。
pub(super) fn handle_preset_open(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: PresetTargetParams = parse_params(params, "preset.open")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let preset = state.core.open_preset(&workspace_id, &parsed.preset_id)?;
    Ok(json!({ "preset": preset }))
}

/// 槽位占位页【在此处重新打开】：已运行则先弹确认窗，确认后保留令牌重启到该槽位。
pub(super) async fn handle_preset_reopen_slot(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetSlotParams = parse_params(params, "preset.reopen_slot")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugin = state
        .core
        .reopen_preset_slot(&workspace_id, &parsed.preset_id, &parsed.plugin_id)
        .await?;
    Ok(json!({ "plugin": plugin }))
}
