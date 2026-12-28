//! 工作区主窗状态存取：读取与写回 `.cogx/workspace.json` 的 `main_window`。

use std::path::PathBuf;

use crate::CogxError;
use crate::contract::MainWindowState;
use crate::contract::WorkspaceId;
use crate::read_workspace_meta;
use crate::update_main_window_state;

use crate::runtime::state::CoreRuntime;

impl CoreRuntime {
    // 通过登记表找到工作区根目录，不依赖工作区运行时是否已加载。
    fn workspace_root_path(&self, workspace_id: &WorkspaceId) -> Option<PathBuf> {
        let registry = self.workspace.registry();
        for record in registry.records() {
            if &record.workspace_id == workspace_id {
                return Some(PathBuf::from(&record.path));
            }
        }
        None
    }

    /// 读取工作区主窗上次保存的位置尺寸。
    pub fn workspace_main_window_state(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Option<MainWindowState> {
        let root = self.workspace_root_path(workspace_id)?;
        read_workspace_meta(&root).main_window
    }

    /// 写回工作区主窗位置尺寸到 `workspace.json`；不依赖运行时是否卸载。
    pub fn save_workspace_main_window_state(
        &self,
        workspace_id: &WorkspaceId,
        state: MainWindowState,
    ) -> anyhow::Result<()> {
        let Some(root) = self.workspace_root_path(workspace_id) else {
            return Err(CogxError::not_found("workspace is not registered").into());
        };
        update_main_window_state(&root, state)
    }

    /// 读取独立 Dock 窗口上次保存的位置尺寸。
    pub fn workspace_dock_window_state(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Option<MainWindowState> {
        let root = self.workspace_root_path(workspace_id)?;
        read_workspace_meta(&root).dock_window
    }

    /// 写回独立 Dock 窗口位置尺寸到 `workspace.json`；不依赖运行时是否卸载。
    pub fn save_workspace_dock_window_state(
        &self,
        workspace_id: &WorkspaceId,
        state: MainWindowState,
    ) -> anyhow::Result<()> {
        let Some(root) = self.workspace_root_path(workspace_id) else {
            return Err(CogxError::not_found("workspace is not registered").into());
        };
        let mut meta = read_workspace_meta(&root);
        meta.dock_window = Some(state);
        crate::write_workspace_meta(&root, &meta)
    }
}
