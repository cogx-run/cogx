//! 宿主插件运行实例 API：实例列表、Solo 窗口外观读取/更新、居中与开发者工具。

use std::sync::Arc;

use cogx_core::contract::PluginInstanceListParams;
use cogx_core::contract::PluginInstanceListResult;
use cogx_core::contract::PluginInstanceResult;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginScopedParams;
use cogx_core::contract::PluginWindowDevtoolsParams;
use cogx_core::contract::PluginWindowResult;
use cogx_core::contract::PluginWindowUpdateParams;
use cogx_core::contract::RunningPluginView;
use cogx_core::contract::SortOrder;
use cogx_core::contract::SortRule;
use cogx_core::contract::apply_sort;
use cogx_core::contract::matches_search;
use cogx_core::contract::normalize_search;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
use cogx_core::window_state::SoloAppearancePatch;
use serde_json::Value;

use super::super::parse_params;
use super::super::result_value;
use crate::state::ServerState;

/// 列出工作区运行中的插件实例：支持搜索、排序与分页。
pub(crate) async fn handle_plugin_instances_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginInstanceListParams = parse_params(params, "plugin.instances.list")?;
    let mut instances = state
        .core
        .call(move |core| core.list_running_plugins(&parsed.workspace_id))
        .await??;
    if let Some(needle) = normalize_search(parsed.search.as_deref()) {
        instances.retain(|instance| {
            let mode_text = match instance.mode {
                PluginMode::Dock => "dock",
                PluginMode::Solo => "solo",
                PluginMode::Wallpaper => "wallpaper",
            };
            matches_search(
                &[
                    instance.plugin_id.as_str(),
                    instance.title.as_str(),
                    mode_text,
                ],
                &needle,
            )
        });
    }
    let rules: [SortRule<RunningPluginView>; 4] = [
        SortRule {
            keys: &["default"],
            default_order: SortOrder::Asc,
            compare: None,
        },
        SortRule {
            keys: &["title", "name"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| {
                left.title
                    .to_lowercase()
                    .cmp(&right.title.to_lowercase())
                    .then_with(|| left.plugin_id.cmp(&right.plugin_id))
            }),
        },
        SortRule {
            keys: &["id"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| left.plugin_id.cmp(&right.plugin_id)),
        },
        SortRule {
            keys: &["started"],
            default_order: SortOrder::Asc,
            compare: Some(|left, right| {
                left.started_at
                    .unwrap_or(i64::MIN)
                    .cmp(&right.started_at.unwrap_or(i64::MIN))
            }),
        },
    ];
    apply_sort(
        &mut instances,
        parsed.sort.as_deref(),
        parsed.order,
        &rules,
        "running plugin",
    )?;
    let window = resolve_page(parsed.page, parsed.page_size);
    let (page_instances, total, has_more) = paginate(instances, window);
    result_value(PluginInstanceListResult {
        instances: page_instances,
        page: window.page,
        page_size: window.page_size,
        total,
        has_more,
    })
}

/// 读取插件 Solo 窗口外观设置与可选运行中快照。
pub(crate) async fn handle_plugin_window_get(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.window.get")?;
    let (state_value, instance) = state
        .core
        .call(move |core| core.plugin_window_state(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    result_value(PluginWindowResult {
        state: state_value,
        instance,
    })
}

/// 更新插件 Solo 窗口外观设置：写盘并在运行中 Solo 实例上实时应用。
pub(crate) async fn handle_plugin_window_update(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginWindowUpdateParams = parse_params(params, "plugin.window.update")?;
    let patch = SoloAppearancePatch {
        always_on_top: parsed.always_on_top,
        click_through: parsed.click_through,
        titlebar: parsed.titlebar,
        transparent: parsed.transparent,
        show_in_taskbar: parsed.show_in_taskbar,
    };
    let (state_value, instance) = state
        .core
        .call(move |core| core.update_plugin_window(&parsed.workspace_id, &parsed.plugin_id, patch))
        .await??;
    result_value(PluginWindowResult {
        state: state_value,
        instance,
    })
}

/// 把 Solo/Weblet 窗口拉回主显示器中央。
pub(crate) async fn handle_plugin_window_center(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.window.center")?;
    let instance = state
        .core
        .call(move |core| core.center_plugin_window(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    result_value(PluginInstanceResult { instance })
}

/// 控制 Solo/Weblet 窗口开发者工具开关。
pub(crate) async fn handle_plugin_window_devtools(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginWindowDevtoolsParams = parse_params(params, "plugin.window.devtools")?;
    let instance = state
        .core
        .call(move |core| {
            core.set_plugin_window_devtools(&parsed.workspace_id, &parsed.plugin_id, parsed.open)
        })
        .await??;
    result_value(PluginInstanceResult { instance })
}
