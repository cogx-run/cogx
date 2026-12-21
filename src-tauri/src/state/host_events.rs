//! 宿主页面连接与广播：登记连接作用域、按规则过滤推送，以及窗口操作请求出口。

use cogx_core::HostScope;
use cogx_core::contract::EventName;
use cogx_core::contract::HOST_SENDER;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PushFrame;
use cogx_core::identity::TokenIdentity;
use serde_json::Value;
use serde_json::json;

use super::HostConnection;
use super::ServerState;
use crate::window::WindowRequest;

impl ServerState {
    /// 登记一条宿主页面连接：保存连接编号、窗口标签与由令牌推导的作用域。
    ///
    /// 只有能推导出宿主窗口作用域的令牌会进入登记表；每条请求都会刷新一次。
    pub fn register_host_connection(
        &self,
        connection_id: PageConnectionId,
        identity: &TokenIdentity,
    ) {
        let scope = match HostScope::from_identity(identity) {
            Some(value) => value,
            None => return,
        };
        let is_control = matches!(scope, HostScope::Control);
        let entry = HostConnection {
            connection_id,
            window_label: identity.window_label.clone(),
            scope,
        };
        {
            let mut connections = self
                .host_connections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            connections.insert(connection_id, entry);
        }
        if is_control {
            let pending = {
                let mut slot = self
                    .pending_settings_open
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                slot.take()
            };
            if let Some(data) = pending {
                self.broadcast_host_event("settings-open", data);
            }
            for data in self.limits.take_pending_alerts() {
                self.broadcast_host_event("plugin-rate-limit", data);
            }
        }
    }

    /// 页面连接断开时移除宿主连接登记。
    pub fn remove_host_connection(&self, connection_id: PageConnectionId) {
        let mut connections = self
            .host_connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        connections.remove(&connection_id);
    }

    /// 按作用域向宿主页面连接广播一条推送帧；无匹配连接时静默跳过。
    ///
    /// 控制中心接收全部事件，工作区窗口只接收本工作区相关事件与导入进度，dialog 浮窗不接收广播。
    pub fn broadcast_host_event(&self, event: &str, data: Value) {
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
        let connections: Vec<HostConnection> = {
            let guard = self
                .host_connections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.values().cloned().collect()
        };
        for connection in connections {
            if !connection.scope.allows_event(event, &data) {
                continue;
            }
            self.send_frame(connection.connection_id, bytes.clone());
        }
    }

    /// 向指定运行中插件的全部页面连接推送一条事件。
    pub(crate) fn push_plugin_event_to_instance(
        &self,
        workspace_id: &cogx_core::contract::WorkspaceId,
        plugin_id: &cogx_core::contract::PluginId,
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
            let tokens = self
                .tokens
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match tokens.find_plugin(workspace_id, plugin_id) {
                Some((_, identity)) => identity.page_connections,
                None => return,
            }
        };
        for connection in connections {
            self.send_frame(connection, bytes.clone());
        }
    }

    /// 向全部运行中的插件页面连接广播一条宿主保留事件。
    pub(crate) fn broadcast_plugin_event(&self, event: &str, data: Value) {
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
            let tokens = self
                .tokens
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
            self.send_frame(connection, bytes.clone());
        }
    }

    /// 通知宿主前端当前工作区的插件状态有变化。
    pub(crate) fn notify_plugins_changed(&self, workspace_id: &cogx_core::contract::WorkspaceId) {
        self.broadcast_host_event(
            "plugins-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
    }

    /// 通知宿主前端当前工作区的分屏预设状态有变化。
    pub(crate) fn notify_presets_changed(&self, workspace_id: &cogx_core::contract::WorkspaceId) {
        self.broadcast_host_event(
            "presets-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
    }

    /// 通知宿主前端当前工作区的程序坞配置有变化。
    pub(crate) fn notify_dock_changed(&self, workspace_id: &cogx_core::contract::WorkspaceId) {
        self.broadcast_host_event(
            "dock-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
    }

    /// 通知工作区窗口聚焦指定分屏预设页面。
    pub(crate) fn notify_preset_focus(
        &self,
        workspace_id: &cogx_core::contract::WorkspaceId,
        preset_id: &cogx_core::contract::PresetId,
    ) {
        self.broadcast_host_event(
            "preset-focus",
            json!({
                "workspace_id": workspace_id.as_str(),
                "preset_id": preset_id.as_str(),
            }),
        );
    }

    /// 推送或暂存一次控制中心插件面板定位请求。
    pub(crate) fn emit_settings_open(&self, data: Value) {
        let has_control = {
            let connections = self
                .host_connections
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            connections
                .values()
                .any(|item| matches!(item.scope, HostScope::Control))
        };
        if has_control {
            self.broadcast_host_event("settings-open", data);
            return;
        }
        let mut slot = self
            .pending_settings_open
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *slot = Some(data);
    }

    // 把窗口操作发送给窗口层；测试或无窗口环境下忽略。
    pub(crate) fn request_window(&self, request: WindowRequest) {
        let sender = {
            let guard = self
                .window_requests
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.clone()
        };
        if let Some(sender) = sender {
            let _ = sender.send(request);
        }
    }
}
