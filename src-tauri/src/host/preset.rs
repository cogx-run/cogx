// 宿主场景预设 API：列表、详情、保存、删除、打开与槽位占位确认重启。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::OkResult;
use cogx_core::contract::PresetListParams;
use cogx_core::contract::PresetListResult;
use cogx_core::contract::PresetResult;
use cogx_core::contract::PresetRunModeParams;
use cogx_core::contract::PresetSetParams;
use cogx_core::contract::PresetSlotParams;
use cogx_core::contract::PresetTargetParams;
use cogx_core::contract::RemovedResult;
use cogx_core::contract::SortOrder;
use cogx_core::contract::contains_search;
use cogx_core::contract::normalize_search;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
use cogx_core::runtime::workspace::PresetReopenStep;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 列出工作区场景预设：支持搜索、排序与分页。
pub(super) async fn handle_preset_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetListParams = parse_params(params, "preset.list")?;
    let mut presets = state
        .core
        .call(move |core| core.list_presets(&parsed.workspace_id))
        .await??;
    if let Some(needle) = normalize_search(parsed.search.as_deref()) {
        presets.retain(|preset| {
            let haystack = format!("{} {}", preset.preset_id.as_str(), preset.name);
            contains_search(&haystack, &needle)
        });
    }
    let order = parsed.order.unwrap_or(SortOrder::Asc);
    let sort_key = parsed.sort.as_deref().unwrap_or("default");
    match sort_key {
        "default" => {
            if order == SortOrder::Desc {
                presets.reverse();
            }
        }
        "name" | "title" => presets.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.preset_id.cmp(&right.preset_id))
        }),
        "id" => presets.sort_by(|left, right| left.preset_id.cmp(&right.preset_id)),
        other => {
            return Err(
                CogxError::invalid_argument(format!("unsupported preset sort: {other}")).into(),
            );
        }
    }
    if order == SortOrder::Desc && sort_key != "default" {
        presets.reverse();
    }
    let window = resolve_page(parsed.page, parsed.page_size);
    let (page_presets, total, has_more) = paginate(presets, window);
    result_value(PresetListResult {
        presets: page_presets,
        page: window.page,
        page_size: window.page_size,
        total,
        has_more,
    })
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

/// 以指定临时模式运行场景预设：wallpaper 走全局槽位轮转，dock/solo 走临时承载模式。
pub(super) async fn handle_preset_run_mode(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetRunModeParams = parse_params(params, "preset.run_mode")?;
    let mode = parsed.mode;
    let workspace_id = parsed.workspace_id;
    let preset_id = parsed.preset_id;
    if mode == cogx_core::contract::PluginMode::Wallpaper {
        let monitors = crate::platform::display::list_monitors(state.app_handle.as_ref());
        let monitors_for_core = monitors.clone();
        let workspace_for_core = workspace_id.clone();
        let preset_for_core = preset_id.clone();
        state
            .core
            .call(move |core| {
                core.start_wallpaper_target(
                    &workspace_for_core,
                    cogx_core::contract::WallpaperTargetKind::Preset,
                    preset_for_core.as_str(),
                    &monitors_for_core,
                )
            })
            .await??;
        return result_value(OkResult { ok: true });
    }
    state
        .core
        .call(move |core| core.open_preset_with_mode(&workspace_id, &preset_id, Some(mode)))
        .await??;
    result_value(OkResult { ok: true })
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
