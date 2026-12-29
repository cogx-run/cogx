//! 工作区主窗关闭流程：默认保留 Solo、独立预设与独立 Dock 窗口，仅清理主窗及内嵌实例。

use crate::contract::WorkspaceId;
use crate::contract::WorkspaceView;
use crate::runtime::state::CoreRuntime;
use crate::runtime::state::PluginStopScope;
use crate::runtime::window_request::WindowRequest;
use serde_json::json;

impl CoreRuntime {
    /// 关闭工作区主窗：只影响主窗及其内嵌插件，不关闭 Solo、独立预设与独立 Dock 窗口。
    ///
    /// `stop_plugins` 为 true 时联动关闭所有插件：关闭分屏预设承载窗口并终止工作区内全部插件实例。
    pub fn close_workspace_main_window(
        &self,
        workspace_id: &WorkspaceId,
        stop_plugins: bool,
    ) -> anyhow::Result<WorkspaceView> {
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)?
        };
        if stop_plugins {
            self.save_or_clear_tab_snapshot(workspace_id);
            self.close_all_presets(workspace_id);
            self.stop_plugins(workspace_id, &PluginStopScope::Workspace);
            self.clear_wallpaper_slots_for_workspace(workspace_id);
        }
        if self.is_workspace_open(workspace_id) {
            self.request_window(WindowRequest::CloseWorkspace {
                workspace_id: workspace_id.clone(),
            });
        }
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        if stop_plugins {
            self.broadcast_host_event(
                crate::contract::HOST_EVENT_PLUGINS_CHANGED,
                json!({ "workspace_id": workspace_id.as_str() }),
            );
        }
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.lifecycle",
            "CLOSE_WINDOW_REQUESTED",
            Some(format!("name={} stop_plugins={stop_plugins}", record.name).as_str()),
        );
        Ok(self.workspace_view(&record, false))
    }

    /// 工作区主窗被用户关闭后的收尾：保存标签快照、结束主窗内嵌实例，保留独立窗口。
    ///
    /// Solo、独立预设与独立 Dock 窗口继续运行；仅当已无存活窗口与运行实例时才卸载运行时。
    pub fn handle_workspace_main_window_closed(&self, workspace_id: &WorkspaceId) {
        self.save_or_clear_tab_snapshot(workspace_id);
        if !self.has_workspace_runtime(workspace_id) {
            return;
        }
        let main_label = crate::address::workspace_label(workspace_id);
        let terminated = self.stop_plugins(
            workspace_id,
            &PluginStopScope::Window {
                window_label: main_label,
            },
        );
        if terminated > 0 {
            self.broadcast_host_event(
                crate::contract::HOST_EVENT_PLUGINS_CHANGED,
                json!({ "workspace_id": workspace_id.as_str() }),
            );
        }
        self.broadcast_host_event(
            crate::contract::HOST_EVENT_WORKSPACES_CHANGED,
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        self.logger.log_system(
            "info",
            Some(workspace_id),
            None,
            "workspace.lifecycle",
            "CLOSED_WITH_WINDOW",
            Some(format!("terminated_main_instances={terminated}").as_str()),
        );
        self.unload_workspace_if_idle(workspace_id);
    }
}
