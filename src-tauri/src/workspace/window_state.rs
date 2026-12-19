//! 工作区主窗状态存取：读取与写回 `.cogx/workspace.json` 的 `main_window`。

use std::path::PathBuf;

use cogx_core::CogxError;
use cogx_core::contract::MainWindowState;
use cogx_core::contract::WorkspaceId;
use cogx_core::read_workspace_meta;
use cogx_core::update_main_window_state;

use crate::state::ServerState;

impl ServerState {
    // 通过登记表找到工作区根目录，不依赖工作区运行时是否已加载。
    fn workspace_root_path(&self, workspace_id: &WorkspaceId) -> Option<PathBuf> {
        let registry = match self.workspace_registry.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        for record in registry.records() {
            if &record.workspace_id == workspace_id {
                return Some(PathBuf::from(&record.path));
            }
        }
        None
    }

    /// 读取工作区主窗上次保存的位置尺寸。
    pub(crate) fn workspace_main_window_state(
        &self,
        workspace_id: &WorkspaceId,
    ) -> Option<MainWindowState> {
        let root = self.workspace_root_path(workspace_id)?;
        read_workspace_meta(&root).main_window
    }

    /// 写回工作区主窗位置尺寸到 `workspace.json`；不依赖运行时是否卸载。
    pub(crate) fn save_workspace_main_window_state(
        &self,
        workspace_id: &WorkspaceId,
        state: MainWindowState,
    ) -> anyhow::Result<()> {
        let Some(root) = self.workspace_root_path(workspace_id) else {
            return Err(CogxError::not_found("workspace is not registered").into());
        };
        update_main_window_state(&root, state)
    }
}
