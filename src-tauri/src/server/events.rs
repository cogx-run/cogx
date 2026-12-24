//! Web 服务层事件投递：把 Core 的领域事件按 HostScope 过滤并编码成推送帧。

use serde_json::Value;

use cogx_core::contract::EventName;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::runtime::ports::EventSink;
use cogx_core::runtime::state::CoreRuntime;
use cogx_core::runtime::state::HostConnection;

use super::push::encode_push;

/// Web 服务层事件端口实现：Core 决定事件与接收范围，这里负责帧编码、过滤与发送。
#[derive(Debug, Default)]
pub struct WebEventSink;

impl EventSink for WebEventSink {
    fn broadcast_host_event(&self, core: &CoreRuntime, event: &str, data: Value) {
        let Ok(event_name) = EventName::parse(event) else {
            return;
        };
        let Ok(bytes) = encode_push(&event_name, data.clone(), false, &[]) else {
            return;
        };
        let connections: Vec<HostConnection> = core.connections().host_connections_snapshot();
        for connection in connections {
            if !connection.scope.allows_event(event, &data) {
                continue;
            }
            core.send_frame(connection.connection_id, bytes.clone());
        }
    }

    fn push_plugin_event_to_instance(
        &self,
        core: &CoreRuntime,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        event: &str,
        data: Value,
    ) {
        let Ok(event_name) = EventName::parse(event) else {
            return;
        };
        let Ok(bytes) = encode_push(&event_name, data, false, &[]) else {
            return;
        };
        let connections = core.plugin_page_connections(workspace_id, plugin_id);
        for connection in connections {
            core.send_frame(connection, bytes.clone());
        }
    }

    fn broadcast_plugin_event(&self, core: &CoreRuntime, event: &str, data: Value) {
        let Ok(event_name) = EventName::parse(event) else {
            return;
        };
        let Ok(bytes) = encode_push(&event_name, data, false, &[]) else {
            return;
        };
        let connections = core.all_plugin_page_connections();
        for connection in connections {
            core.send_frame(connection, bytes.clone());
        }
    }

    fn push_injection_change(
        &self,
        core: &CoreRuntime,
        workspace_id: &WorkspaceId,
        plugin_id: &PluginId,
        enabled: bool,
    ) {
        crate::server::injection::push_navbar_change(core, workspace_id, plugin_id, enabled);
    }

    fn push_theme_change(&self, core: &CoreRuntime, workspace_id: Option<&WorkspaceId>) {
        crate::server::injection::push_theme_change(core, workspace_id);
    }
}
