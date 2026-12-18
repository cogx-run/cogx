// 宿主插件 API：列出插件、收藏/启用切换、打开与关闭实例。
// 导入相关方法拆在 `plugin/import.rs`。

use std::sync::Arc;

use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

pub(crate) mod import;

/// `plugin.list` 入参。
#[derive(Debug, Deserialize)]
struct PluginListParams {
    /// 目标工作区短 ID。
    workspace_id: String,
}

/// 收藏/启用/打开/关闭共用的插件定位入参。
#[derive(Debug, Deserialize)]
struct PluginTargetParams {
    /// 目标工作区短 ID。
    workspace_id: String,
    /// 插件标识 `<source>.<plugin-name>`。
    plugin_id: String,
}

/// `plugin.set_favorite` 入参。
#[derive(Debug, Deserialize)]
struct PluginFavoriteParams {
    /// 目标工作区短 ID。
    workspace_id: String,
    /// 插件标识。
    plugin_id: String,
    /// 是否收藏。
    favorited: bool,
}

/// `plugin.set_enabled` 入参。
#[derive(Debug, Deserialize)]
struct PluginEnabledParams {
    /// 目标工作区短 ID。
    workspace_id: String,
    /// 插件标识。
    plugin_id: String,
    /// 是否启用。
    enabled: bool,
}

/// `plugin.set_auto_reload` 入参。
#[derive(Debug, Deserialize)]
struct PluginAutoReloadParams {
    /// 目标工作区短 ID。
    workspace_id: String,
    /// 插件标识。
    plugin_id: String,
    /// 是否开启源码变化自动重载。
    auto_reload: bool,
}

/// 列出工作区插件视图（收藏在前、未收藏已安装在后）。
pub(super) fn handle_plugin_list(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: PluginListParams = parse_params(params, "plugin.list")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugins = state.list_plugins(&workspace_id)?;
    Ok(json!({ "plugins": plugins }))
}

/// 收藏或取消收藏插件；取消收藏会结束运行中的实例。
pub(super) fn handle_plugin_set_favorite(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginFavoriteParams = parse_params(params, "plugin.set_favorite")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugin_id = PluginId::parse(&parsed.plugin_id)?;
    let plugin = state.set_plugin_favorite(&workspace_id, &plugin_id, parsed.favorited)?;
    Ok(json!({ "plugin": plugin }))
}

/// 启用或禁用插件；禁用会结束运行中的实例。
pub(super) fn handle_plugin_set_enabled(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginEnabledParams = parse_params(params, "plugin.set_enabled")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugin_id = PluginId::parse(&parsed.plugin_id)?;
    let plugin = state.set_plugin_enabled(&workspace_id, &plugin_id, parsed.enabled)?;
    Ok(json!({ "plugin": plugin }))
}

/// 设置插件源码变化自动重载开关；不改变授权与运行实例。
pub(super) fn handle_plugin_set_auto_reload(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginAutoReloadParams = parse_params(params, "plugin.set_auto_reload")?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugin_id = PluginId::parse(&parsed.plugin_id)?;
    let plugin = state.set_plugin_auto_reload(&workspace_id, &plugin_id, parsed.auto_reload)?;
    Ok(json!({ "plugin": plugin }))
}

/// 打开插件实例；要求已收藏且启用。
pub(super) fn handle_plugin_open(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_plugin_target(params, "plugin.open")?;
    let plugin = state.open_plugin(&workspace_id, &plugin_id)?;
    Ok(json!({ "plugin": plugin }))
}

/// 关闭插件实例，收藏与启用状态保持不变。
pub(super) fn handle_plugin_close(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_plugin_target(params, "plugin.close")?;
    let plugin = state.close_plugin(&workspace_id, &plugin_id)?;
    Ok(json!({ "plugin": plugin }))
}

// 解析工作区短 ID 与插件标识。
fn parse_plugin_target(params: Value, method: &str) -> anyhow::Result<(WorkspaceId, PluginId)> {
    let parsed: PluginTargetParams = parse_params(params, method)?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugin_id = PluginId::parse(&parsed.plugin_id)?;
    Ok((workspace_id, plugin_id))
}
