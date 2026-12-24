// 插件 API：`cogx.plugin.run` 唤醒同工作区另一个插件，`cogx.plugin.exit` 结束自身实例。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginMode;
use cogx_core::contract::PluginName;
use cogx_core::contract::WorkspaceId;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use crate::state::ServerState;
use crate::state::WakeOptions;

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
    let raw_target = parsed.target.trim();
    if raw_target.is_empty() || raw_target.contains('*') {
        return Err(
            CogxError::invalid_argument("plugin.run target must be an exact plugin id").into(),
        );
    }
    let target_id = resolve_target(sender_plugin_id, raw_target)?;
    let workspace_id = workspace_id.clone();
    state
        .core
        .call(move |core| -> anyhow::Result<()> {
            let runtime = core.workspace_runtime(&workspace_id)?;
            runtime.rescan()?;
            let scanned = match runtime.scanned_plugin(&target_id) {
                Some(value) => value,
                None => {
                    return Err(
                        CogxError::not_found("plugin is not installed in this workspace").into(),
                    );
                }
            };
            let entry = runtime.entry(&target_id);
            let source = target_id.source()?;
            let is_built_in = source.is_built_in();
            let (favorited, enabled) = match &entry {
                Some(item) => (item.favorited, item.enabled),
                None => (is_built_in, is_built_in),
            };
            if !is_built_in && !favorited {
                return Err(
                    CogxError::new(ErrorCode::NotFound, "plugin is not in this workspace").into(),
                );
            }
            if !enabled {
                return Err(CogxError::new(
                    ErrorCode::NotSupported,
                    "plugin is disabled; enable it in Control Center first",
                )
                .into());
            }
            let already_running = {
                let tokens = core
                    .tokens()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                tokens.find_plugin(&workspace_id, &target_id).is_some()
            };
            if !already_running {
                let is_weblet = scanned.meta.weblet.is_some();
                let mode = if is_weblet {
                    PluginMode::Solo
                } else {
                    entry
                        .as_ref()
                        .and_then(|item| item.default_mode)
                        .unwrap_or(scanned.meta.default_mode)
                };
                if mode == PluginMode::Dock {
                    let label = cogx_core::address::workspace_label(&workspace_id);
                    let main_open = {
                        let tokens = core
                            .tokens()
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner());
                        tokens.lookup_by_label(&label).is_some()
                    };
                    if !main_open {
                        return Err(CogxError::new(
                            ErrorCode::NotSupported,
                            "workspace main window is not open",
                        )
                        .into());
                    }
                }
            }
            let options = WakeOptions {
                focus_when_running: true,
                notify_failure: false,
                ..WakeOptions::default()
            };
            core.open_plugin_internal(&workspace_id, &target_id, options)?;
            Ok(())
        })
        .await??;
    Ok(json!({ "ok": true }))
}

// 目标不带点时按发送方来源解析为同源插件。
fn resolve_target(sender: &PluginId, raw: &str) -> anyhow::Result<PluginId> {
    if raw.contains('.') {
        return PluginId::parse(raw);
    }
    let source = sender.source()?;
    let plugin_name = PluginName::parse(raw)?;
    Ok(PluginId::from_parts(&source, &plugin_name))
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
    let result = state
        .core
        .call(move |core| -> anyhow::Result<Value> {
            let token_text = {
                let tokens = core
                    .tokens()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                tokens
                    .find_by_domain(&domain)
                    .map(|(token, _)| token.as_str().to_string())
            };
            let terminated = core.terminate_plugin_instance(&workspace_id, &plugin_id);
            let Some(_) = terminated else {
                return Err(CogxError::not_found("plugin instance has ended").into());
            };
            if let Some(token) = token_text {
                core.mark_token_ended(&token);
            }
            core.logger().log_system(
                "info",
                Some(&workspace_id),
                Some(&plugin_id),
                "plugin.exit",
                "EXITED",
                None,
            );
            core.notify_plugins_changed(&workspace_id);
            Ok(json!({ "ok": true }))
        })
        .await??;
    Ok(result)
}
