//! 宿主插件运行实例 API：实例列表、Solo/Weblet 窗口外观、形态切换、出界居中与开发者工具。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::OkResult;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginRuntimeListParams;
use cogx_core::contract::PluginRuntimeListResult;
use cogx_core::contract::PluginRuntimeResult;
use cogx_core::contract::PluginRuntimeWindowDevtoolsParams;
use cogx_core::contract::PluginRuntimeWindowModeParams;
use cogx_core::contract::PluginScopedParams;
use cogx_core::contract::PluginSoloAppearanceResult;
use cogx_core::contract::PluginWindowUpdateParams;
use cogx_core::contract::SortOrder;
use cogx_core::contract::contains_search;
use cogx_core::contract::normalize_search;
use cogx_core::contract::paginate;
use cogx_core::contract::resolve_page;
use cogx_core::window_state::SoloAppearancePatch;
use serde_json::Value;

use super::super::parse_params;
use super::super::result_value;
use crate::state::ServerState;

/// 列出工作区运行中的插件实例：支持搜索、排序与分页。
pub(crate) async fn handle_plugin_runtime_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginRuntimeListParams = parse_params(params, "plugin.runtime.list")?;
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
            let haystack = format!(
                "{} {} {}",
                instance.plugin_id.as_str(),
                instance.title,
                mode_text
            );
            contains_search(&haystack, &needle)
        });
    }
    let order = parsed.order.unwrap_or(SortOrder::Asc);
    let sort_key = parsed.sort.as_deref().unwrap_or("default");
    match sort_key {
        "default" => {
            if order == SortOrder::Desc {
                instances.reverse();
            }
        }
        "title" | "name" => instances.sort_by(|left, right| {
            left.title
                .to_lowercase()
                .cmp(&right.title.to_lowercase())
                .then_with(|| left.plugin_id.cmp(&right.plugin_id))
        }),
        "id" => instances.sort_by(|left, right| left.plugin_id.cmp(&right.plugin_id)),
        "started" => instances.sort_by(|left, right| {
            left.started_at
                .unwrap_or(i64::MIN)
                .cmp(&right.started_at.unwrap_or(i64::MIN))
        }),
        other => {
            return Err(CogxError::invalid_argument(format!(
                "unsupported running plugin sort: {other}"
            ))
            .into());
        }
    }
    if order == SortOrder::Desc && sort_key != "default" {
        instances.reverse();
    }
    let window = resolve_page(parsed.page, parsed.page_size);
    let (page_instances, total, has_more) = paginate(instances, window);
    result_value(PluginRuntimeListResult {
        instances: page_instances,
        page: window.page,
        page_size: window.page_size,
        total,
        has_more,
    })
}

/// 读取插件 Solo 窗口外观设置（运行与否均可）。
pub(crate) async fn handle_plugin_appearance_get(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.appearance.get")?;
    let solo_state = state
        .core
        .call(move |core| core.plugin_solo_appearance(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    result_value(PluginSoloAppearanceResult { state: solo_state })
}

/// 更新插件 Solo 窗口外观设置；运行中时同步实时应用到窗口。
pub(crate) async fn handle_plugin_appearance_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginWindowUpdateParams = parse_params(params, "plugin.appearance.set")?;
    let patch = SoloAppearancePatch {
        always_on_top: parsed.always_on_top,
        click_through: parsed.click_through,
        titlebar: parsed.titlebar,
        transparent: parsed.transparent,
    };
    let solo_state = state
        .core
        .call(move |core| {
            core.set_plugin_solo_appearance(&parsed.workspace_id, &parsed.plugin_id, patch)
        })
        .await??;
    result_value(PluginSoloAppearanceResult { state: solo_state })
}

/// 局部更新 Solo/Weblet 窗口外观并实时生效。
pub(crate) async fn handle_plugin_runtime_window_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginWindowUpdateParams = parse_params(params, "plugin.runtime.window.set")?;
    let patch = SoloAppearancePatch {
        always_on_top: parsed.always_on_top,
        click_through: parsed.click_through,
        titlebar: parsed.titlebar,
        transparent: parsed.transparent,
    };
    let instance = state
        .core
        .call(move |core| {
            core.set_plugin_window_appearance(&parsed.workspace_id, &parsed.plugin_id, patch)
        })
        .await??;
    result_value(PluginRuntimeResult { instance })
}

/// 在 Solo/Weblet 与 Dock 之间切换运行形态。
pub(crate) async fn handle_plugin_runtime_window_switch_mode(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginRuntimeWindowModeParams =
        parse_params(params, "plugin.runtime.window.switch_mode")?;
    state
        .core
        .call(move |core| {
            core.switch_plugin_mode(&parsed.workspace_id, &parsed.plugin_id, parsed.mode)
        })
        .await??;
    result_value(OkResult { ok: true })
}

/// 把 Solo/Weblet 窗口拉回主显示器中央。
pub(crate) async fn handle_plugin_runtime_window_center(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.runtime.window.center")?;
    let instance = state
        .core
        .call(move |core| core.center_plugin_window(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    result_value(PluginRuntimeResult { instance })
}

/// 控制 Solo/Weblet 窗口开发者工具开关。
pub(crate) async fn handle_plugin_runtime_window_devtools(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginRuntimeWindowDevtoolsParams =
        parse_params(params, "plugin.runtime.window.devtools")?;
    let instance = state
        .core
        .call(move |core| {
            core.set_plugin_window_devtools(&parsed.workspace_id, &parsed.plugin_id, parsed.open)
        })
        .await??;
    result_value(PluginRuntimeResult { instance })
}
