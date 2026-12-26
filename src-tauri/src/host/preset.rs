// 宿主场景预设 API：列表、详情、保存、删除、打开与槽位占位确认重启。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::OkResult;
use cogx_core::contract::PresetListResult;
use cogx_core::contract::PresetResult;
use cogx_core::contract::PresetSetParams;
use cogx_core::contract::PresetSlotParams;
use cogx_core::contract::PresetTargetParams;
use cogx_core::contract::RemovedResult;
use cogx_core::contract::WorkspaceIdParams;
use cogx_core::runtime::workspace::PresetReopenStep;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 列出工作区场景预设。
pub(super) async fn handle_preset_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "preset.list")?;
    let presets = state
        .core
        .call(move |core| core.list_presets(&parsed.workspace_id))
        .await??;
    result_value(PresetListResult { presets })
}

/// 读取单个场景预设。
pub(super) async fn handle_preset_detail(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetTargetParams = parse_params(params, "preset.detail")?;
    let preset_id = parsed.preset_id.clone();
    let workspace_id = parsed.workspace_id;
    let presets = state
        .core
        .call(move |core| core.list_presets(&workspace_id))
        .await??;
    for preset in presets {
        if preset.preset_id == preset_id {
            return result_value(PresetResult { preset });
        }
    }
    Err(CogxError::not_found("preset not found").into())
}

/// 新建或更新场景预设。
pub(super) async fn handle_preset_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetSetParams = parse_params(params, "preset.set")?;
    let preset = state
        .core
        .call(move |core| core.save_preset(&parsed.workspace_id, parsed.preset))
        .await??;
    result_value(PresetResult { preset })
}

/// 删除场景预设。
pub(super) async fn handle_preset_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetTargetParams = parse_params(params, "preset.delete")?;
    let removed = state
        .core
        .call(move |core| core.delete_preset(&parsed.workspace_id, &parsed.preset_id))
        .await??;
    result_value(RemovedResult { removed })
}

/// 打开或聚焦场景预设。
pub(super) async fn handle_preset_open(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetTargetParams = parse_params(params, "preset.open")?;
    let preset = state
        .core
        .call(move |core| core.open_preset(&parsed.workspace_id, &parsed.preset_id))
        .await??;
    result_value(PresetResult { preset })
}

/// 关闭场景预设：撤销预设能力、终止槽位插件并返回最新预设视图。
pub(super) async fn handle_preset_close(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetTargetParams = parse_params(params, "preset.close")?;
    let preset = state
        .core
        .call(move |core| core.close_preset(&parsed.workspace_id, &parsed.preset_id))
        .await??;
    result_value(PresetResult { preset })
}

/// 槽位占位页【在此处重新打开】：已运行则先弹确认窗，确认后保留令牌重启到该槽位。
pub(super) async fn handle_preset_reopen_slot(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetSlotParams = parse_params(params, "preset.reopen_slot")?;
    let workspace_id = parsed.workspace_id;
    let preset_id = parsed.preset_id;
    let plugin_id = parsed.plugin_id;
    let begin_workspace = workspace_id.clone();
    let begin_preset = preset_id.clone();
    let begin_plugin = plugin_id.clone();
    let step = state
        .core
        .call(move |core| core.begin_preset_reopen(&begin_workspace, &begin_preset, &begin_plugin))
        .await??;
    if let PresetReopenStep::AwaitConfirm { receiver } = step {
        let confirmed = receiver.await.unwrap_or(false);
        state
            .core
            .call(move |core| {
                core.finish_preset_reopen(&workspace_id, &preset_id, &plugin_id, confirmed)
            })
            .await??;
    }
    result_value(OkResult { ok: true })
}
