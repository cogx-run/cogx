// 宿主插件 API：列出插件、收藏/启用切换、打开与关闭实例、配置、说明书、删除与源码入口。
// 导入相关方法拆在 `plugin/import.rs`。

use std::sync::Arc;

use cogx_core::contract::PluginConfig;
use cogx_core::contract::PluginUpdateParams;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::params::WorkspacePluginParams;
use super::params::parse_workspace_id;
use super::params::parse_workspace_plugin;
use super::parse_params;
use crate::state::ServerState;

pub(crate) mod import;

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

/// 合并更新插件状态与偏好：只处理传入的补丁字段，返回最新插件视图。
pub(super) fn handle_plugin_update(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginUpdateParams = parse_params(params, "plugin.update")?;
    let patch = &parsed.patch;
    let mut view = None;
    if let Some(favorited) = patch.favorited {
        view = Some(state.core.set_plugin_favorite(
            &parsed.workspace_id,
            &parsed.plugin_id,
            favorited,
        )?);
    }
    if let Some(enabled) = patch.enabled {
        view = Some(state.core.set_plugin_enabled(
            &parsed.workspace_id,
            &parsed.plugin_id,
            enabled,
        )?);
    }
    if let Some(auto_reload) = patch.auto_reload {
        view = Some(state.core.set_plugin_auto_reload(
            &parsed.workspace_id,
            &parsed.plugin_id,
            auto_reload,
        )?);
    }
    if let Some(navbar) = patch.navbar {
        view = Some(state.core.set_plugin_navbar(
            &parsed.workspace_id,
            &parsed.plugin_id,
            navbar,
        )?);
    }
    if let Some(open_with_workspace) = patch.open_with_workspace {
        view = Some(state.core.set_plugin_open_with_workspace(
            &parsed.workspace_id,
            &parsed.plugin_id,
            open_with_workspace,
        )?);
    }
    if let Some(mode) = patch.default_mode {
        view = Some(state.core.set_plugin_default_mode(
            &parsed.workspace_id,
            &parsed.plugin_id,
            Some(mode),
        )?);
    }
    if patch.clear_default_mode == Some(true) {
        view = Some(state.core.set_plugin_default_mode(
            &parsed.workspace_id,
            &parsed.plugin_id,
            None,
        )?);
    }
    let plugin = match view {
        Some(value) => value,
        None => state
            .core
            .plugin_view(&parsed.workspace_id, &parsed.plugin_id)?,
    };
    Ok(json!({ "plugin": plugin }))
}

/// 打开插件实例；要求已收藏且启用。
pub(super) fn handle_plugin_open(state: &Arc<ServerState>, params: Value) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "plugin.open")?;
    let plugin = state.core.open_plugin(&workspace_id, &plugin_id)?;
    Ok(json!({ "plugin": plugin }))
}

/// 关闭插件实例，收藏与启用状态保持不变。
pub(super) fn handle_plugin_close(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let (workspace_id, plugin_id) = parse_workspace_plugin(params, "plugin.close")?;
    let plugin = state.core.close_plugin(&workspace_id, &plugin_id)?;
    Ok(json!({ "plugin": plugin }))
}

/// 克隆插件为新的本地插件；内置插件拒绝克隆。
pub(super) fn handle_plugin_clone(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginCloneParams = parse_params(params, "plugin.clone")?;
    let (workspace_id, plugin_id) = parsed.target.parse_ids()?;
    let plugin = state
        .core
        .clone_plugin(&workspace_id, &plugin_id, parsed.copy_data)?;
    Ok(json!({ "plugin": plugin }))
}

/// `plugin.set_config` 入参：插件定位加提交的配置值。
#[derive(Debug, Deserialize)]
struct PluginSetConfigParams {
    #[serde(flatten)]
    target: WorkspacePluginParams,
    config: PluginConfig,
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
    let config = state
        .core
        .save_plugin_config(&workspace_id, &plugin_id, &parsed.config)?;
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
    state.core.delete_plugin(&workspace_id, &plugin_id)?;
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
