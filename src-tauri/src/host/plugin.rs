// 宿主插件 API：列表、详情、偏好设置、配置、打开关闭、克隆删除与源码入口。
// 导入相关方法拆在 `plugin/import.rs`。

use std::sync::Arc;

use cogx_core::contract::PluginCloneParams;
use cogx_core::contract::PluginConfigSetParams;
use cogx_core::contract::PluginScopedParams;
use cogx_core::contract::PluginUpdateParams;
use cogx_core::contract::WorkspaceIdParams;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

pub(crate) mod import;
pub(crate) mod runtime;

/// 列出工作区插件资源（收藏在前、未收藏已安装在后）。
pub(super) async fn handle_plugin_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WorkspaceIdParams = parse_params(params, "plugin.list")?;
    let plugins = state
        .core
        .call(move |core| core.list_plugins(&parsed.workspace_id))
        .await??;
    Ok(json!({ "plugins": plugins }))
}

/// 读取插件详情：原始资源加说明书原文。
pub(super) async fn handle_plugin_detail(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.detail")?;
    let detail = state
        .core
        .call(move |core| core.plugin_detail(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    Ok(json!({ "plugin": detail.plugin, "readme": detail.readme }))
}

/// 合并更新插件状态与偏好：只处理传入的字段，返回最新插件资源。
pub(super) async fn handle_plugin_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginUpdateParams = parse_params(params, "plugin.set")?;
    let plugin = state
        .core
        .call(move |core| core.update_plugin(&parsed.workspace_id, &parsed.plugin_id, &parsed))
        .await??;
    Ok(json!({ "plugin": plugin }))
}

/// 打开插件实例；要求已收藏且启用。
pub(super) async fn handle_plugin_open(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.open")?;
    state
        .core
        .call(move |core| core.open_plugin(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    Ok(json!({ "ok": true }))
}

/// 关闭插件实例，收藏与启用状态保持不变。
pub(super) async fn handle_plugin_close(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.close")?;
    state
        .core
        .call(move |core| core.close_plugin(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    Ok(json!({ "ok": true }))
}

/// 克隆插件为新的本地插件；内置插件拒绝克隆。
pub(super) async fn handle_plugin_clone(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginCloneParams = parse_params(params, "plugin.clone")?;
    let plugin = state
        .core
        .call(move |core| {
            core.clone_plugin(&parsed.workspace_id, &parsed.plugin_id, parsed.copy_data)
        })
        .await??;
    Ok(json!({ "plugin": plugin }))
}

/// 读取插件配置当前生效值；配置 schema 从插件详情的 meta.config 读取。
pub(super) async fn handle_plugin_get_config(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.config.get")?;
    let (config, _schema) = state
        .core
        .call(move |core| core.plugin_config(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    Ok(json!({ "config": config }))
}

/// 保存插件配置：校验归一化、写盘并推送运行中实例。
pub(super) async fn handle_plugin_set_config(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginConfigSetParams = parse_params(params, "plugin.config.set")?;
    let config = state
        .core
        .call(move |core| {
            core.save_plugin_config(&parsed.workspace_id, &parsed.plugin_id, &parsed.config)
        })
        .await??;
    Ok(json!({ "config": config }))
}

/// 删除私有插件：快照源码后删除代码与清单，数据保留。
pub(super) async fn handle_plugin_delete(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.delete")?;
    state
        .core
        .call(move |core| core.delete_plugin(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    Ok(json!({ "removed": true }))
}

/// 在系统文件管理器中打开私有插件源码目录。
pub(super) async fn handle_plugin_open_source_dir(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginScopedParams = parse_params(params, "plugin.open_source_dir")?;
    let directory = state
        .core
        .call(move |core| core.plugin_source_directory(&parsed.workspace_id, &parsed.plugin_id))
        .await??;
    crate::platform::opener::open_directory(state.app_handle.as_ref(), &directory)?;
    Ok(json!({ "ok": true }))
}
