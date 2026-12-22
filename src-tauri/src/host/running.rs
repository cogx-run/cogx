//! 宿主运行中插件 API：实例列表、Solo/Weblet 窗口外观、形态切换、出界居中与开发者工具。

use std::sync::Arc;

use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginWindowUpdateParams;
use cogx_core::window_state::SoloAppearancePatch;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::params::WorkspacePluginParams;
use super::params::parse_workspace_id;
use super::params::parse_workspace_plugin;
use super::parse_params;
use crate::state::ServerState;

/// `plugin.window.switch_mode` 入参：插件定位加目标运行形态。
#[derive(Debug, Deserialize)]
struct SwitchModeParams {
    /// 目标工作区与插件标识。
    #[serde(flatten)]
    target: WorkspacePluginParams,
    /// 目标形态：`solo` 或 `dock`。
    mode: PluginMode,
}

/// `plugin.window.devtools` 入参：插件定位加开发者工具开关。
#[derive(Debug, Deserialize)]
struct WindowDevtoolsParams {
    /// 目标工作区与插件标识。
    #[serde(flatten)]
    target: WorkspacePluginParams,
    /// 是否打开开发者工具。
    open: bool,
}

/// 列出工作区运行中的插件实例。
pub(super) fn handle_plugin_running_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "plugin.running_list")?;
    let plugins = state.list_running_plugins(&workspace_id)?;
    Ok(json!({ "plugins": plugins }))
}

/// 局部更新 Solo/Weblet 窗口外观并实时生效。
pub(super) fn handle_plugin_set_window_appearance(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginWindowUpdateParams = parse_params(params, "plugin.window.update")?;
    let patch = SoloAppearancePatch {
        always_on_top: parsed.always_on_top,
        click_through: parsed.click_through,
        frame: parsed.frame,
        opacity: parsed.opacity,
        background_color: parsed.background_color,
    };
    let plugin =
        state
            .core
            .set_plugin_window_appearance(&parsed.workspace_id, &parsed.plugin_id, patch)?;
    Ok(json!({ "plugin": plugin }))
}

/// 在 Solo/Weblet 与 Dock 之间切换运行形态。
pub(super) fn handle_plugin_switch_mode(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SwitchModeParams = parse_params(params, "plugin.window.switch_mode")?;
    let plugin = state.core.switch_plugin_mode(
        &parsed.target.workspace_id,
        &parsed.target.plugin_id,
        parsed.mode,
    )?;
    Ok(json!({ "plugin": plugin }))
}

/// 把 Solo/Weblet 窗口拉回主显示器中央。
pub(super) fn handle_plugin_center_window(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "plugin.window.center")?;
    let plugin = state.core.center_plugin_window(&workspace_id, &plugin_id)?;
    Ok(json!({ "plugin": plugin }))
}

/// 控制 Solo/Weblet 窗口开发者工具开关。
pub(super) fn handle_plugin_set_window_devtools(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WindowDevtoolsParams = parse_params(params, "plugin.window.devtools")?;
    let plugin = state.core.set_plugin_window_devtools(
        &parsed.target.workspace_id,
        &parsed.target.plugin_id,
        parsed.open,
    )?;
    Ok(json!({ "plugin": plugin }))
}
