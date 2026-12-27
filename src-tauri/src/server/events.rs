//! Web 服务层事件投递：把 Core 的领域事件按工作区归属过滤并编码成推送帧。

use std::sync::Arc;
use std::sync::Mutex;

use serde_json::Value;

use cogx_core::contract::EventName;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::lock_recover;
use cogx_core::runtime::ports::EventSink;
use cogx_core::runtime::state::CoreRuntime;
use cogx_core::runtime::state::HostConnection;

use super::push::encode_push;
use crate::state::ControlThemeContext;

// 编码一条推送帧；事件名非法或编码失败时写系统日志并返回 None。
fn encode_event_push(
    core: &CoreRuntime,
    event: &str,
    data: Value,
    context: &str,
) -> Option<Vec<u8>> {
    let event_name = match EventName::parse(event) {
        Ok(value) => value,
        Err(error) => {
            core.logger().log_system(
                "warn",
                None,
                None,
                "event.push",
                "INVALID_EVENT",
                Some(format!("context={context} event={event} error={error}").as_str()),
            );
            return None;
        }
    };
    match encode_push(&event_name, data, false, &[]) {
        Ok(bytes) => Some(bytes),
        Err(error) => {
            core.logger().log_system(
                "warn",
                None,
                None,
                "event.push",
                "ENCODE_FAILED",
                Some(format!("context={context} event={event} error={error}").as_str()),
            );
            None
        }
    }
}

/// Web 服务层事件端口实现：Core 决定事件与接收范围，这里负责帧编码、过滤与发送。
#[derive(Debug)]
pub struct WebEventSink {
    /// 本地服务监听端口；主题链接推送需要拼出完整地址。
    port: u16,
    /// 控制中心主题上下文；控制中心窗口的主题链接按它选择来源。
    control_theme_context: Arc<Mutex<ControlThemeContext>>,
    /// 基础样式原文；主题切换时给 Weblet 重新拼出文档级滚动条/选区样式。
    base_style: String,
}

impl WebEventSink {
    /// 创建事件端口实现，绑定本地服务端口、控制中心主题上下文与基础样式。
    pub fn new(
        port: u16,
        control_theme_context: Arc<Mutex<ControlThemeContext>>,
        base_style: String,
    ) -> Self {
        Self {
            port,
            control_theme_context,
            base_style,
        }
    }
}

impl EventSink for WebEventSink {
    fn broadcast_host_event(&self, core: &CoreRuntime, event: &str, data: Value) {
        let Some(bytes) = encode_event_push(core, event, data.clone(), "host_broadcast") else {
            return;
        };
        let connections: Vec<HostConnection> = core.connections().host_connections_snapshot();
        for connection in connections {
            if !connection.accepts_event(&data) {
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
        let Some(bytes) = encode_event_push(core, event, data, "plugin_instance") else {
            return;
        };
        let connections = core.plugin_page_connections(workspace_id, plugin_id);
        for connection in connections {
            core.send_frame(connection, bytes.clone());
        }
    }

    fn broadcast_plugin_event(&self, core: &CoreRuntime, event: &str, data: Value) {
        let Some(bytes) = encode_event_push(core, event, data, "plugin_broadcast") else {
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
        crate::server::injection::push_theme_change(core, workspace_id, &self.base_style);
        let control_workspace = {
            let guard = lock_recover(&self.control_theme_context);
            guard.effective_workspace().cloned()
        };
        crate::server::theme::push_theme_links(core, self.port, control_workspace.as_ref(), None);
    }
}
