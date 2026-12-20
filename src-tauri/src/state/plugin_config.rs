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
        let root = {
            let workspaces = match self.workspaces.read() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            workspaces
                .get(workspace_id)
                .map(|runtime| runtime.root.clone())
        };
        match root {
            Some(root) => cogx_core::effective_config(&root, plugin_id, schema),
            None => cogx_core::resolve_config(schema, &json!({})),
        }
    }

    /// 配置发生变化后通知运行中实例：先推内部配置快照，再推公开 `config` 事件（data 为空对象）。
    pub(crate) fn push_config_update(
        &self,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        config: &PluginConfig,
    ) {
        let snapshot = serde_json::to_value(config).unwrap_or_else(|_| json!({}));
        self.push_plugin_event_to_instance(
            workspace_id,
            plugin_id,
            "_cogx_config",
            json!({ "config": snapshot }),
        );
        self.push_plugin_event_to_instance(workspace_id, plugin_id, "config", json!({}));
    }
}
