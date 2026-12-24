//! 宿主插件运行实例 API：实例列表、Solo/Weblet 窗口外观、形态切换、出界居中与开发者工具。

use std::sync::Arc;

use cogx_core::contract::PluginRuntimeWindowDevtoolsParams;
use cogx_core::contract::PluginRuntimeWindowModeParams;
use cogx_core::contract::PluginScopedParams;
use cogx_core::contract::PluginWindowUpdateParams;
use cogx_core::contract::WorkspaceIdParams;
use cogx_core::window_state::SoloAppearancePatch;
use serde_json::Value;
use serde_json::json;

use super::super::parse_params;
use crate::state::ServerState;

/// 列出工作区运行中的插件实例。
pub(crate) async fn handle_plugin_runtime_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "plugin.runtime.list")?;
    let instances = state
        .core
        .call(move |core| core.list_running_plugins(&parsed.workspace_id))
        .await??;
    Ok(json!({ "instances": instances }))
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
        frame: parsed.frame,
        opacity: parsed.opacity,
        background_color: parsed.background_color,
    };
    let instance = state
        .core
        .call(move |core| {
            core.set_plugin_window_appearance(&parsed.workspace_id, &parsed.plugin_id, patch)
        })
        .await??;
    Ok(json!({ "instance": instance }))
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
    Ok(json!({ "ok": true }))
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
    Ok(json!({ "instance": instance }))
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
    Ok(json!({ "instance": instance }))
}
