//! 工作区资源管理器运行时入口：按工作区短 ID 找到根目录并委托给纯文件逻辑。

use std::path::PathBuf;

use crate::contract::WorkspaceFileEntry;
use crate::contract::WorkspaceFileListResult;
use crate::contract::WorkspaceFilePreviewResult;
use crate::contract::WorkspaceFileSearchResult;
use crate::contract::identifiers::WorkspaceId;
use crate::workspace_explorer;

use super::CoreRuntime;

impl CoreRuntime {
    // 读取工作区登记目录，供资源管理器与预览共用。
    fn explorer_root(&self, workspace_id: &WorkspaceId) -> anyhow::Result<PathBuf> {
        let record = {
            let registry = self.workspace.registry();
            registry.record_or_not_found(workspace_id)?
        };
        Ok(PathBuf::from(&record.path))
    }

    /// 列出工作区指定目录的单层内容；`path` 为空表示工作区根。
    pub fn workspace_files_list(
        &self,
        workspace_id: &WorkspaceId,
        path: &str,
    ) -> anyhow::Result<WorkspaceFileListResult> {
        let root = self.explorer_root(workspace_id)?;
        workspace_explorer::list_workspace_entries(&root, path)
    }

    /// 在工作区目录内新建空文件，返回新建文件的条目视图。
    pub fn workspace_file_create(
        &self,
        workspace_id: &WorkspaceId,
        path: &str,
    ) -> anyhow::Result<WorkspaceFileEntry> {
        let root = self.explorer_root(workspace_id)?;
        workspace_explorer::create_workspace_file(&root, path)
    }

    /// 读取工作区文件只读预览；文本、图片、HTML 或占位类型由扩展名、内容与文件打开规则决定。
    pub fn workspace_file_preview(
        &self,
        workspace_id: &WorkspaceId,
        path: &str,
    ) -> anyhow::Result<WorkspaceFilePreviewResult> {
        let root = self.explorer_root(workspace_id)?;
        let meta = crate::read_workspace_meta(&root);
        let extension = crate::file_open::extension_of_path(path);
        let rule =
            crate::file_open::rule_for_extension(&meta.preferences.file_open, extension.as_deref());
        let launchers = crate::lock_recover(&self.launchers).list();
        let openers = crate::file_open::effective_openers(
            &meta.preferences.file_open,
            extension.as_deref(),
            &launchers,
        );
        let fixed = extension
            .as_deref()
            .map(crate::file_open::is_fixed_preview_extension)
            .unwrap_or(false);
        let preview_enabled = fixed || rule.as_ref().map(|rule| rule.preview).unwrap_or(true);
        let mut preview = if preview_enabled {
            workspace_explorer::read_workspace_preview(&root, path)?
        } else {
            workspace_explorer::unsupported_workspace_preview(&root, path)?
        };
        preview.openers = openers;
        Ok(preview)
    }

    /// 搜索工作区文件名与文本内容。
    pub fn workspace_files_search(
        &self,
        workspace_id: &WorkspaceId,
        query: &str,
        limit: Option<u32>,
    ) -> anyhow::Result<WorkspaceFileSearchResult> {
        let root = self.explorer_root(workspace_id)?;
        workspace_explorer::search_workspace_files(&root, query, limit)
    }
}
