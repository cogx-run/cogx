//! 宿主页面连接与事件决定：登记连接归属、决定事件何时触发，以及窗口操作请求出口。
//!
//! 帧编码、工作区过滤与连接发送由 Web 服务层通过 `EventSink` 完成。

use crate::address::CONTROL_WINDOW_LABEL;
use crate::contract::PageConnectionId;
use crate::identity::TokenIdentity;
use serde_json::Value;
use serde_json::json;

use super::CoreRuntime;
use super::HostConnection;
use crate::lock_recover;
use crate::runtime::window_request::WindowRequest;

impl CoreRuntime {
    /// 登记一条宿主页面连接：保存连接编号、窗口标签与工作区归属。
    ///
    /// 只有宿主窗口令牌会进入登记表；每条请求都会刷新一次。
    pub fn register_host_connection(
        &self,
        connection_id: PageConnectionId,
        identity: &TokenIdentity,
    ) {
        if !identity.is_host_window() {
            return;
        }
        let is_control = identity.window_label() == Some(CONTROL_WINDOW_LABEL);
        let entry = HostConnection {
            connection_id,
            window_kind: identity.window_kind(),
            window_label: identity.window_label().map(str::to_string),
            workspace_id: identity.workspace_id().cloned(),
        };
        self.connections.register_host(connection_id, entry);
        if is_control {
            let pending = {
                let mut slot = lock_recover(&self.pending_settings_open);
                slot.take()
            };
            if let Some(data) = pending {
                self.broadcast_host_event(crate::contract::HOST_EVENT_SETTINGS_OPEN, data);
            }
            for data in self.limits.take_pending_alerts() {
                self.broadcast_host_event(crate::contract::HOST_EVENT_PLUGIN_RATE_LIMIT, data);
            }
        }
    }

    /// 页面连接断开时移除宿主连接登记。
    pub fn remove_host_connection(&self, connection_id: PageConnectionId) {
        self.connections.remove_host(connection_id);
    }

    /// 按作用域向宿主页面连接广播一条事件；投递细节由 Web 服务层的 `EventSink` 负责。
    pub fn broadcast_host_event(&self, event: &str, data: Value) {
        self.event_sink.broadcast_host_event(self, event, data);
    }

    /// 向指定运行中插件的全部页面连接推送一条事件；接收者判定由 Core 给出。
    pub fn push_plugin_event_to_instance(
        &self,
        workspace_id: &crate::contract::WorkspaceId,
        plugin_id: &crate::contract::PluginId,
        event: &str,
        data: Value,
    ) {
        self.event_sink
            .push_plugin_event_to_instance(self, workspace_id, plugin_id, event, data);
    }

    /// 向全部运行中的插件页面连接广播一条宿主保留事件；投递由 Web 服务层完成。
    pub fn broadcast_plugin_event(&self, event: &str, data: Value) {
        self.event_sink.broadcast_plugin_event(self, event, data);
    }

    /// 通知宿主前端当前工作区的插件状态有变化，并请求窗口层重同步全局快捷键。
    pub fn notify_plugins_changed(&self, workspace_id: &crate::contract::WorkspaceId) {
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_PLUGINS_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.request_window(WindowRequest::SyncShortcuts);
    }

    /// 通知宿主前端当前工作区的分屏预设状态有变化。
    pub fn notify_presets_changed(&self, workspace_id: &crate::contract::WorkspaceId) {
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_PRESETS_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
    }

    /// 通知宿主前端当前工作区的程序坞配置有变化。
    pub fn notify_dock_changed(&self, workspace_id: &crate::contract::WorkspaceId) {
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_DOCK_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
    }

    /// 通知工作区窗口聚焦指定分屏预设页面；聚焦前确保预设标签页已打开。
    pub fn notify_preset_focus(
        &self,
        workspace_id: &crate::contract::WorkspaceId,
        preset_id: &crate::contract::PresetId,
    ) {
        self.ensure_preset_tab_by_id(workspace_id, preset_id);
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_PRESET_FOCUS,
            json!({
                "workspace_id": workspace_id.as_str(),
                "preset_id": preset_id.as_str(),
            }),
        );
    }

    /// 推送或暂存一次控制中心插件面板定位请求。
    pub fn emit_settings_open(&self, data: Value) {
        let has_control = self.connections.has_control();
        if has_control {
            self.broadcast_host_event(crate::contract::HOST_EVENT_SETTINGS_OPEN, data);
            return;
        }
        let mut slot = lock_recover(&self.pending_settings_open);
        *slot = Some(data);
    }

    /// 把窗口操作交给窗口层端口；测试或无窗口环境下忽略。
    pub fn request_window(&self, request: WindowRequest) {
        self.window_port.request_window(request);
    }
}
