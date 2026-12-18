// 宿主插件 API：列出插件、收藏/启用切换、打开与关闭实例。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;

/// `plugin.list` 入参。
#[derive(Debug, Deserialize)]
struct PluginListParams {
    workspace_id: String,
}

/// 收藏/启用/打开/关闭共用的插件定位入参。
#[derive(Debug, Deserialize)]
struct PluginTargetParams {
    workspace_id: String,
    plugin_id: String,
}

/// `plugin.set_favorite` 入参。
#[derive(Debug, Deserialize)]
struct PluginFavoriteParams {
    workspace_id: String,
    plugin_id: String,
    favorited: bool,
}

/// `plugin.set_enabled` 入参。
#[derive(Debug, Deserialize)]
struct PluginEnabledParams {
    workspace_id: String,
    plugin_id: String,
    enabled: bool,
}

pub(super) fn handle_plugin_list(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let parsed: PluginListParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid plugin.list params: {error}"))
    })?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugins = state.list_plugins(&workspace_id)?;
    Ok(json!({ "plugins": plugins }))
}

pub(super) fn handle_plugin_set_favorite(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginFavoriteParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid plugin.set_favorite params: {error}"))
    })?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugin_id = PluginId::parse(&parsed.plugin_id)?;
    let plugin = state.set_plugin_favorite(&workspace_id, &plugin_id, parsed.favorited)?;
    Ok(json!({ "plugin": plugin }))
}

pub(super) fn handle_plugin_set_enabled(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginEnabledParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid plugin.set_enabled params: {error}"))
    })?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugin_id = PluginId::parse(&parsed.plugin_id)?;
    let plugin = state.set_plugin_enabled(&workspace_id, &plugin_id, parsed.enabled)?;
    Ok(json!({ "plugin": plugin }))
}

pub(super) fn handle_plugin_open(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_plugin_target(params, "plugin.open")?;
    let plugin = state.open_plugin(&workspace_id, &plugin_id)?;
    Ok(json!({ "plugin": plugin }))
}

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
    let parsed: PluginTargetParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid {method} params: {error}"))
    })?;
    let workspace_id = WorkspaceId::parse(&parsed.workspace_id)?;
    let plugin_id = PluginId::parse(&parsed.plugin_id)?;
    Ok((workspace_id, plugin_id))
}
