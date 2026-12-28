// 插件 API：`cogx.plugin.run` 唤醒同工作区另一个插件，`cogx.plugin.exit` 结束自身实例。
//
// 本模块只解析入参并调用 Core；添加到工作区/启用校验、形态判断与生命周期操作都在 Core 实现。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;

/// `plugin.run` 入参：目标插件标识或同源插件名。
#[derive(Debug, Deserialize)]
struct PluginRunParams {
    target: String,
}

/// 处理 `cogx.plugin.run`：300 毫秒内再次调用拒绝，每分钟最多 60 次。
pub(super) async fn handle_plugin_run(
    state: &Arc<ServerState>,
    workspace_id: &WorkspaceId,
    sender_plugin_id: &PluginId,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: PluginRunParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid plugin.run params: {error}"))
    })?;
    let workspace_id = workspace_id.clone();
    let sender_plugin_id = sender_plugin_id.clone();
    state
        .core
        .call(move |core| {
            core.run_plugin_from_plugin(&workspace_id, &sender_plugin_id, &parsed.target)
        })
        .await??;
    Ok(json!({ "ok": true }))
}

/// 处理 `cogx.plugin.exit`：结束自身实例，关闭展示面并吊销令牌；后续请求返回 NOT_FOUND。
pub(super) async fn handle_plugin_exit(
    state: &Arc<ServerState>,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    domain: &str,
) -> anyhow::Result<Value> {
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let domain = domain.to_string();
    state
        .core
        .call(move |core| core.exit_plugin_from_self(&workspace_id, &plugin_id, &domain))
        .await??;
    Ok(json!({ "ok": true }))
}
