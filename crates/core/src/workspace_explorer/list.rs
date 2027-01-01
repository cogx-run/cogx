//! 工作区单层目录列举。

use std::path::Path;

use cogx_fs as fs;

use crate::contract::WorkspaceFileEntry;
use crate::contract::WorkspaceFileListResult;
use crate::error::CogxError;
use crate::file::validate_explorer_relative_path;
use crate::storage::MAX_STORAGE_LIST_ENTRIES;
use crate::storage::list_entries_raw;

/// 列出工作区单层目录：不隐藏 `.` 开头条目，跳过符号链接，目录在前按名称升序，超过上限截断。
pub fn list_workspace_entries(
    root: &Path,
    relative: &str,
) -> anyhow::Result<WorkspaceFileListResult> {
    let canonical_root = fs::canonicalize(root).map_err(|error| {
        CogxError::internal(format!("failed to resolve workspace root: {error}"))
    })?;
    let base_path = if relative.is_empty() {
        String::new()
    } else {
        validate_explorer_relative_path(relative)?
    };
    let (entries, truncated) = list_entries_raw(
        &canonical_root,
        &base_path,
        MAX_STORAGE_LIST_ENTRIES,
        true,
        &|_, _| true,
    )?;
    let mut items: Vec<WorkspaceFileEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        let name = entry
            .path
            .rsplit('/')
            .next()
            .unwrap_or(&entry.path)
            .to_string();
        items.push(WorkspaceFileEntry {
            path: entry.path,
            name,
            is_directory: entry.is_directory,
            size: entry.size,
            modified: entry.modified,
        });
    }
    items.sort_by(|left, right| {
        right
            .is_directory
            .cmp(&left.is_directory)
            .then_with(|| left.name.cmp(&right.name))
    });
    Ok(WorkspaceFileListResult { items, truncated })
}
