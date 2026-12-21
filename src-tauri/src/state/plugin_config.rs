//! 插件配置状态辅助：按工作区磁盘读取生效配置，并在配置变更后向运行中实例推送。

use cogx_core::contract::PluginConfig;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use serde_json::Value;
use serde_json::json;

use super::ServerState;

impl ServerState {
    /// 读取指定插件当前的生效配置；工作区未打开或文件缺失时按 schema 默认值降级。
    pub(crate) fn effective_plugin_config(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        schema: &Value,
    ) -> PluginConfig {
        if let Some(config) = self.plugin_config_snapshot(workspace_id, plugin_id) {
            return config;
        }
        let root = {
            let workspaces = self.workspace.runtimes();
            workspaces
                .get(workspace_id)
                .map(|runtime| runtime.root.clone())
        };
        match root {
            Some(root) => cogx_core::effective_config(&root, plugin_id, schema),
            None => cogx_core::resolve_config(schema, &json!({})),
        }
    }

    /// 配置发生变化后通知运行中实例：先推内部配置快照，再推公开 `config-change` 事件（含变更键列表）。
    pub(crate) fn push_config_update(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        config: &PluginConfig,
        changes: &[String],
    ) {
        let snapshot = serde_json::to_value(config).unwrap_or_else(|_| json!({}));
        self.push_plugin_event_to_instance(
            workspace_id,
            plugin_id,
            "_cogx_config",
            json!({ "config": snapshot }),
        );
        self.push_plugin_event_to_instance(
            workspace_id,
            plugin_id,
            "config-change",
            json!({ "changes": changes }),
        );
    }
}

/// 计算两份生效配置之间变化的顶层键集合，按字典序稳定输出。
pub(crate) fn changed_config_keys(previous: &PluginConfig, next: &PluginConfig) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    for (key, value) in &previous.0 {
        if next.0.get(key) != Some(value) {
            keys.push(key.clone());
        }
    }
    for key in next.0.keys() {
        if !previous.0.contains_key(key) {
            keys.push(key.clone());
        }
    }
    keys.sort();
    keys.dedup();
    keys
}
