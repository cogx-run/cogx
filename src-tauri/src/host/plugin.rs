// 宿主插件 API：列出插件、收藏/启用切换、打开与关闭实例、配置、说明书、删除与源码入口。
// 导入相关方法拆在 `plugin/import.rs`。

use std::sync::Arc;

use cogx_core::contract::PluginConfig;
use cogx_core::contract::PluginMode;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::params::WorkspacePluginParams;
use super::params::parse_workspace_id;
use super::params::parse_workspace_plugin;
use super::parse_params;
use crate::state::ServerState;

pub(crate) mod import;

/// `plugin.set_favorite` 入参：插件定位加收藏开关。
#[derive(Debug, Deserialize)]
struct PluginFavoriteParams {
    /// 目标工作区与插件标识。
    #[serde(flatten)]
    target: WorkspacePluginParams,
    /// 是否收藏。
    favorited: bool,
}

/// `plugin.set_enabled` 入参：插件定位加启用开关。
#[derive(Debug, Deserialize)]
struct PluginEnabledParams {
    /// 目标工作区与插件标识。
    #[serde(flatten)]
    target: WorkspacePluginParams,
    /// 是否启用。
    enabled: bool,
}

/// `plugin.set_auto_reload` 入参：插件定位加自动重载开关。
#[derive(Debug, Deserialize)]
struct PluginAutoReloadParams {
    /// 目标工作区与插件标识。
    #[serde(flatten)]
    target: WorkspacePluginParams,
    /// 是否开启源码变化自动重载。
    auto_reload: bool,
}

/// `plugin.clone` 入参：插件定位加是否连同数据复制。
#[derive(Debug, Deserialize)]
struct PluginCloneParams {
    /// 目标工作区与插件标识。
    #[serde(flatten)]
    target: WorkspacePluginParams,
    /// 是否连同存储数据一起复制；默认不复制。
    #[serde(default)]
    copy_data: bool,
}

/// 列出工作区插件视图（收藏在前、未收藏已安装在后）。
pub(super) fn handle_plugin_list(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let workspace_id = parse_workspace_id(params, "plugin.list")?;
    let plugins = state.list_plugins(&workspace_id)?;
    Ok(json!({ "plugins": plugins }))
}

/// 收藏或取消收藏插件；取消收藏会结束运行中的实例。
pub(super) fn handle_plugin_set_favorite(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginFavoriteParams = parse_params(params, "plugin.set_favorite")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
    let plugin = state.set_plugin_favorite(&workspace_id, &plugin_id, parsed.favorited)?;
    Ok(json!({ "plugin": plugin }))
}

/// 启用或禁用插件；禁用会结束运行中的实例。
pub(super) fn handle_plugin_set_enabled(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginEnabledParams = parse_params(params, "plugin.set_enabled")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
    let plugin = state.set_plugin_enabled(&workspace_id, &plugin_id, parsed.enabled)?;
    Ok(json!({ "plugin": plugin }))
}

/// 设置插件源码变化自动重载开关；不改变授权与运行实例。
pub(super) fn handle_plugin_set_auto_reload(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginAutoReloadParams = parse_params(params, "plugin.set_auto_reload")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
    let plugin = state.set_plugin_auto_reload(&workspace_id, &plugin_id, parsed.auto_reload)?;
    Ok(json!({ "plugin": plugin }))
}

/// `plugin.set_navbar` 入参：插件定位加导航栏显示开关。
#[derive(Debug, Deserialize)]
struct PluginNavbarParams {
    #[serde(flatten)]
    target: WorkspacePluginParams,
    navbar: bool,
}

/// 设置导航栏用户覆盖开关；对之后加载或重载的页面生效。
pub(super) fn handle_plugin_set_navbar(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginNavbarParams = parse_params(params, "plugin.set_navbar")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
    let plugin = state.set_plugin_navbar(&workspace_id, &plugin_id, parsed.navbar)?;
    Ok(json!({ "plugin": plugin }))
}

/// 打开插件实例；要求已收藏且启用。
pub(super) fn handle_plugin_open(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "plugin.open")?;
    let plugin = state.open_plugin(&workspace_id, &plugin_id)?;
    Ok(json!({ "plugin": plugin }))
}

/// 关闭插件实例，收藏与启用状态保持不变。
pub(super) fn handle_plugin_close(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "plugin.close")?;
    let plugin = state.close_plugin(&workspace_id, &plugin_id)?;
    Ok(json!({ "plugin": plugin }))
}

/// 克隆插件为新的本地插件；内置插件拒绝克隆。
pub(super) fn handle_plugin_clone(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginCloneParams = parse_params(params, "plugin.clone")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
    let plugin = state.clone_plugin(&workspace_id, &plugin_id, parsed.copy_data)?;
    Ok(json!({ "plugin": plugin }))
}

/// `plugin.set_open_with_workspace` 入参：插件定位加随工作区启用开关。
#[derive(Debug, Deserialize)]
struct PluginOpenWithWorkspaceParams {
    #[serde(flatten)]
    target: WorkspacePluginParams,
    open_with_workspace: bool,
}

/// `plugin.set_default_mode` 入参：插件定位加默认形态。
#[derive(Debug, Deserialize)]
struct PluginDefaultModeParams {
    #[serde(flatten)]
    target: WorkspacePluginParams,
    #[serde(default)]
    mode: Option<PluginMode>,
}

/// `plugin.set_config` 入参：插件定位加提交的配置值。
#[derive(Debug, Deserialize)]
struct PluginSetConfigParams {
    #[serde(flatten)]
    target: WorkspacePluginParams,
    config: PluginConfig,
}

/// 设置插件随工作区启用开关。
pub(super) fn handle_plugin_set_open_with_workspace(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginOpenWithWorkspaceParams =
        parse_params(params, "plugin.set_open_with_workspace")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
    let plugin = state.set_plugin_open_with_workspace(
        &workspace_id,
        &plugin_id,
        parsed.open_with_workspace,
    )?;
    Ok(json!({ "plugin": plugin }))
}

/// 设置插件默认运行形态。
pub(super) fn handle_plugin_set_default_mode(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginDefaultModeParams = parse_params(params, "plugin.set_default_mode")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
    let plugin = state.set_plugin_default_mode(&workspace_id, &plugin_id, parsed.mode)?;
    Ok(json!({ "plugin": plugin }))
}

/// 读取插件配置当前生效值与 schema。
pub(super) fn handle_plugin_get_config(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "plugin.get_config")?;
    let (config, schema) = state.plugin_config(&workspace_id, &plugin_id)?;
    Ok(json!({ "config": config, "schema": schema }))
}

/// 保存插件配置：校验归一化、写盘并推送运行中实例。
pub(super) fn handle_plugin_set_config(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginSetConfigParams = parse_params(params, "plugin.set_config")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
    let config = state.save_plugin_config(&workspace_id, &plugin_id, &parsed.config)?;
    Ok(json!({ "config": config }))
}

/// 读取插件说明书原文。
pub(super) fn handle_plugin_get_readme(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "plugin.get_readme")?;
    let readme = state.plugin_readme(&workspace_id, &plugin_id)?;
    Ok(json!({ "readme": readme }))
}

/// 删除私有插件：快照源码后删除代码与清单，数据保留。
pub(super) fn handle_plugin_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "plugin.delete")?;
    state.delete_plugin(&workspace_id, &plugin_id)?;
    Ok(json!({ "removed": true }))
}

/// 在系统文件管理器中打开私有插件源码目录。
pub(super) fn handle_plugin_open_source_dir(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "plugin.open_source_dir")?;
    let directory = state.plugin_source_directory(&workspace_id, &plugin_id)?;
    super::workspace::open_directory_in_file_manager(state, &directory)?;
    Ok(json!({ "ok": true }))
}
