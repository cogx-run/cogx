//! 工作区管理：偏好、重命名、注销、移动、重新定位、排序、站点数据清理与登记。

use std::path::PathBuf;
use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ExternalEditor;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::WorkspaceView;
use serde_json::json;

use crate::state::ServerState;

impl ServerState {
    /// 更新工作区偏好（清空授权开关、外部编辑器）并写回 `workspace.json`。
    pub fn update_workspace_preferences(
        &self,
        workspace_id: &WorkspaceId,
        clear_auth_on_update: Option<bool>,
        external_editor: Option<ExternalEditor>,
    ) -> anyhow::Result<WorkspaceView> {
        let record = {
            let registry = self
                .workspace_registry
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match registry.record(workspace_id) {
                Some(value) => value,
                None => {
                    return Err(CogxError::not_found(format!(
                        "workspace not found: {}",
                        workspace_id.as_str()
                    ))
                    .into());
                }
            }
        };
        let root = PathBuf::from(&record.path);
        let mut meta = cogx_core::read_workspace_meta(&root);
        if let Some(value) = clear_auth_on_update {
            meta.preferences.clear_auth_on_update = value;
        }
        if let Some(value) = external_editor {
            meta.preferences.external_editor = value;
        }
        cogx_core::write_workspace_meta(&root, &meta)?;
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, self.is_workspace_open(workspace_id)))
    }

    /// 重命名工作区：写盘后广播，返回最新视图。
    pub fn rename_workspace(
        &self,
        workspace_id: &WorkspaceId,
        name: &str,
    ) -> anyhow::Result<WorkspaceView> {
        let record = {
            let mut registry = self
                .workspace_registry
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            registry.rename(workspace_id, name)?
        };
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, self.is_workspace_open(workspace_id)))
    }

    /// 注销工作区：先关闭运行时并清理站点数据，再从索引移除；磁盘文件保留。
    pub fn unregister_workspace(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
    ) -> anyhow::Result<WorkspaceView> {
        let mut plugin_ids: Vec<PluginId> = Vec::new();
        {
            let workspaces = self
                .workspaces
                .read()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(runtime) = workspaces.get(workspace_id) {
                for plugin_id in runtime.scanned_plugin_ids() {
                    if !plugin_ids.contains(&plugin_id) {
                        plugin_ids.push(plugin_id);
                    }
                }
                for entry in runtime.entries_snapshot() {
                    let plugin_id = entry.plugin_id();
                    if !plugin_ids.contains(&plugin_id) {
                        plugin_ids.push(plugin_id);
                    }
                }
            }
        }
        if self.is_workspace_open(workspace_id) {
            let _ = self.close_workspace(workspace_id);
        }
        let record = {
            let mut registry = self
                .workspace_registry
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            registry.unregister(workspace_id)?
        };
        self.remove_site_profiles(workspace_id, &plugin_ids);
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, false))
    }

    /// 移动工作区目录：先关闭运行时，再移动目录并更新索引路径；短 ID 与站点数据保留。
    pub fn move_workspace(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        target: &std::path::Path,
    ) -> anyhow::Result<WorkspaceView> {
        if self.is_workspace_open(workspace_id) {
            let _ = self.close_workspace(workspace_id);
        }
        let record = {
            let mut registry = self
                .workspace_registry
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            registry.move_to(workspace_id, target)?
        };
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, false))
    }

    /// 重新定位失效工作区：关闭运行时并更新登记路径，短 ID 不变。
    pub fn relocate_workspace(
        self: &Arc<Self>,
        workspace_id: &WorkspaceId,
        directory: &std::path::Path,
    ) -> anyhow::Result<WorkspaceView> {
        if self.is_workspace_open(workspace_id) {
            let _ = self.close_workspace(workspace_id);
        }
        let record = {
            let mut registry = self
                .workspace_registry
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            registry.relocate(workspace_id, directory)?
        };
        self.broadcast_host_event(
            "workspaces-changed",
            json!({ "workspace_id": workspace_id.as_str() }),
        );
        Ok(self.workspace_view(&record, false))
    }

    /// 调整工作区顺序：数组顺序即启动顺序，写盘后广播。
    pub fn reorder_workspaces(
        &self,
        ordered: &[WorkspaceId],
    ) -> anyhow::Result<Vec<WorkspaceView>> {
        let records = {
            let mut registry = self
                .workspace_registry
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            registry.reorder(ordered)?
        };
        self.broadcast_host_event("workspaces-changed", json!({}));
        Ok(records
            .iter()
            .map(|record| self.workspace_view(record, self.is_workspace_open(&record.workspace_id)))
            .collect())
    }

    /// 在后台清理指定工作区若干插件的 Weblet 站点数据 profile。
    pub(crate) fn remove_site_profiles(&self, workspace_id: &WorkspaceId, plugin_ids: &[PluginId]) {
        let Some(app) = self.app_handle.clone() else {
            return;
        };
        for plugin_id in plugin_ids {
            let profile = cogx_core::weblet::profile_identifier(workspace_id, plugin_id);
            let app_handle = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = app_handle.remove_profile(profile).await;
            });
        }
    }

    /// 登记工作区：初始化 `.cogx/` 并写入全局登记表，不自动打开。
    pub fn register_workspace(
        &self,
        directory: &str,
        name: Option<&str>,
        open_on_startup: bool,
    ) -> anyhow::Result<WorkspaceView> {
        let mut registry = self
            .workspace_registry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let record = registry.register(std::path::Path::new(directory), name, open_on_startup)?;
        drop(registry);
        let view = self.workspace_view(&record, false);
        self.broadcast_host_event("workspaces-changed", json!({}));
        Ok(view)
    }
}
