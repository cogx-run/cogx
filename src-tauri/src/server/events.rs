//! Web 服务层事件投递：把 Core 的领域事件按 HostScope 过滤并编码成推送帧。

use serde_json::Value;

use cogx_core::contract::EventName;
use cogx_core::contract::HOST_SENDER;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginId;
use cogx_core::contract::PushFrame;
use cogx_core::contract::WorkspaceId;
use cogx_core::runtime::ports::EventSink;
use cogx_core::runtime::state::CoreRuntime;
use cogx_core::runtime::state::HostConnection;

/// Web 服务层事件端口实现：Core 决定事件与接收范围，这里负责帧编码、过滤与发送。
#[derive(Debug, Default)]
pub struct WebEventSink;

impl EventSink for WebEventSink {
    fn broadcast_host_event(&self, core: &CoreRuntime, event: &str, data: Value) {
        let event_name = match EventName::parse(event) {
            Ok(value) => value,
            Err(_) => return,
        };
        let frame = PushFrame {
            event: event_name,
            sender: HOST_SENDER.to_string(),
            data: data.clone(),
            binary: false,
        };
        let bytes = match frame.encode_frame(&[]) {
            Ok(value) => value,
            Err(_) => return,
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
        let event_name = match EventName::parse(event) {
            Ok(value) => value,
            Err(_) => return,
        };
        let frame = PushFrame {
            event: event_name,
            sender: HOST_SENDER.to_string(),
            data,
            binary: false,
        };
        let bytes = match frame.encode_frame(&[]) {
            Ok(value) => value,
            Err(_) => return,
        };
        let connections: Vec<PageConnectionId> = {
            let tokens = core
                .tokens()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match tokens.find_plugin(workspace_id, plugin_id) {
                Some((_, identity)) => identity.page_connections,
                None => return,
            }
        };
        for connection in connections {
            core.send_frame(connection, bytes.clone());
        }
    }

    fn broadcast_plugin_event(&self, core: &CoreRuntime, event: &str, data: Value) {
        let event_name = match EventName::parse(event) {
            Ok(value) => value,
            Err(_) => return,
        };
        let frame = PushFrame {
            event: event_name,
            sender: HOST_SENDER.to_string(),
            data,
            binary: false,
        };
        let bytes = match frame.encode_frame(&[]) {
            Ok(value) => value,
            Err(_) => return,
        };
        let connections: Vec<PageConnectionId> = {
            let tokens = core
                .tokens()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut list: Vec<PageConnectionId> = Vec::new();
            for entry in tokens.plugin_instances() {
                for connection in entry.page_connections {
                    list.push(connection);
                }
            }
            list
        };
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
}
