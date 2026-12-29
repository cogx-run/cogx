// 宿主分屏预设 API：列表、详情、保存、删除、打开与槽位占位确认重启。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::OkResult;
use cogx_core::contract::PresetListParams;
use cogx_core::contract::PresetListResult;
use cogx_core::contract::PresetResult;
use cogx_core::contract::PresetRunParams;
use cogx_core::contract::PresetSaveParams;
use cogx_core::contract::PresetSlotParams;
use cogx_core::contract::PresetTargetParams;
use cogx_core::contract::PresetView;
use cogx_core::contract::RemovedResult;
use cogx_core::contract::SortOrder;
use cogx_core::contract::SortRule;
use cogx_core::contract::apply_sort;
use cogx_core::contract::matches_search;
use cogx_core::contract::normalize_search;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
use cogx_core::runtime::workspace::PresetReopenStep;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 列出工作区分屏预设：支持搜索、排序与分页。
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
        presets
            .retain(|preset| matches_search(&[preset.preset_id.as_str(), &preset.name], &needle));
    }
    let rules: [SortRule<PresetView>; 3] = [
        SortRule {
            keys: &["default"],
            default_order: SortOrder::Asc,
            compare: None,
        },
        SortRule {
            keys: &["name", "title"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| {
                left.name
                    .to_lowercase()
                    .cmp(&right.name.to_lowercase())
                    .then_with(|| left.preset_id.cmp(&right.preset_id))
            }),
        },
        SortRule {
            keys: &["id"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| left.preset_id.cmp(&right.preset_id)),
        },
    ];
    apply_sort(
        &mut presets,
        parsed.sort.as_deref(),
        parsed.order,
        &rules,
        "preset",
    )?;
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

/// 读取单个分屏预设。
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

/// 新建或更新分屏预设。
pub(super) async fn handle_preset_save(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetSaveParams = parse_params(params, "preset.save")?;
    let preset = state
        .core
        .call(move |core| core.save_preset(&parsed.workspace_id, parsed.preset))
        .await??;
    result_value(PresetResult { preset })
}

/// 删除分屏预设。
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

/// 按目标模式运行分屏预设：缺省沿用保存模式，wallpaper 走全局槽位轮转。
pub(super) async fn handle_preset_run(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PresetRunParams = parse_params(params, "preset.run")?;
    let monitors = if parsed.mode == Some(cogx_core::contract::PluginMode::Wallpaper) {
        crate::platform::display::list_monitors(state.app_handle.as_ref())
    } else {
        Vec::new()
    };
    let workspace_id = parsed.workspace_id;
    let preset_id = parsed.preset_id;
    let mode = parsed.mode;
    let preset = state
        .core
        .call(move |core| core.run_preset_mode(&workspace_id, &preset_id, mode, &monitors))
        .await??;
    result_value(PresetResult { preset })
}

/// 关闭分屏预设：撤销预设能力、终止槽位插件并返回最新预设视图。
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
