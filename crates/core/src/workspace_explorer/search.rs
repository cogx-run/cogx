//! 工作区文件搜索：同时匹配文件名与文本内容，跳过符号链接、`.cogx` 与 `.git`。

use std::path::Path;
use std::path::PathBuf;

use cogx_fs as fs;

use super::preview::MAX_PREVIEW_FILE_BYTES;
use crate::contract::WorkspaceFileSearchHit;
use crate::contract::WorkspaceFileSearchKind;
use crate::contract::WorkspaceFileSearchResult;
use crate::error::CogxError;

/// 工作区搜索默认返回条数。
pub const DEFAULT_SEARCH_LIMIT: usize = 50;
/// 工作区搜索单次返回条数上限。
pub const MAX_SEARCH_LIMIT: usize = 200;
/// 工作区搜索最多扫描的文件数，避免大目录卡顿。
const MAX_SEARCH_FILES_VISITED: usize = 4000;
/// 工作区搜索最大目录深度。
const MAX_SEARCH_DEPTH: usize = 12;
/// 内容命中行片段最大字符数。
const MAX_SEARCH_SNIPPET_CHARS: usize = 160;

/// 搜索工作区文件：同时匹配文件名与文本内容，跳过符号链接、`.cogx` 与 `.git` 目录。
///
/// 扫描受文件数与深度上限约束，返回结果按文件名命中优先、再按路径与行号排序。
pub fn search_workspace_files(
    root: &Path,
    query: &str,
    limit: Option<u32>,
) -> anyhow::Result<WorkspaceFileSearchResult> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(WorkspaceFileSearchResult {
            items: Vec::new(),
            truncated: false,
        });
    }
    let needle = trimmed.to_lowercase();
    let max_hits = match limit {
        Some(value) => (value as usize).clamp(1, MAX_SEARCH_LIMIT),
        None => DEFAULT_SEARCH_LIMIT,
    };
    let canonical_root = fs::canonicalize(root).map_err(|error| {
        CogxError::internal(format!("failed to resolve workspace root: {error}"))
    })?;
    let mut hits: Vec<WorkspaceFileSearchHit> = Vec::new();
    let mut truncated = false;
    let mut visited_files = 0usize;
    let mut pending_dirs: Vec<(PathBuf, String, usize)> = vec![(canonical_root, String::new(), 0)];

    'walk: while let Some((directory, relative_dir, depth)) = pending_dirs.pop() {
        if depth > MAX_SEARCH_DEPTH {
            truncated = true;
            continue;
        }
        let read_dir = match fs::read_dir(&directory) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let mut children: Vec<(String, PathBuf, bool)> = Vec::new();
        for item in read_dir {
            let entry = match item {
                Ok(value) => value,
                Err(_) => continue,
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            let file_type = match entry.file_type() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                if name == ".cogx" || name == ".git" {
                    continue;
                }
                children.push((name, entry.path(), true));
                continue;
            }
            if file_type.is_file() {
                children.push((name, entry.path(), false));
            }
        }
        children.sort_by(|left, right| left.0.cmp(&right.0));

        let mut subdirs: Vec<(PathBuf, String, usize)> = Vec::new();
        for (name, path, is_directory) in children {
            if is_directory {
                let next_relative = if relative_dir.is_empty() {
                    name
                } else {
                    format!("{relative_dir}/{name}")
                };
                subdirs.push((path, next_relative, depth + 1));
                continue;
            }
            if hits.len() >= max_hits || visited_files >= MAX_SEARCH_FILES_VISITED {
                truncated = true;
                break 'walk;
            }
            visited_files += 1;
            let relative_path = if relative_dir.is_empty() {
                name.clone()
            } else {
                format!("{relative_dir}/{name}")
            };
            if name.to_lowercase().contains(&needle)
                || relative_path.to_lowercase().contains(&needle)
            {
                hits.push(WorkspaceFileSearchHit {
                    path: relative_path,
                    name,
                    kind: WorkspaceFileSearchKind::Name,
                    line: None,
                    snippet: String::new(),
                });
                continue;
            }
            let metadata = match fs::metadata(&path) {
                Ok(value) => value,
                Err(_) => continue,
            };
            if metadata.len() > MAX_PREVIEW_FILE_BYTES {
                continue;
            }
            let bytes = match fs::read(&path) {
                Ok(value) => value,
                Err(_) => continue,
            };
            let text = match String::from_utf8(bytes) {
                Ok(value) => value,
                Err(_) => continue,
            };
            let mut matched: Option<(u32, String)> = None;
            let mut line_number = 0u32;
            for line in text.lines() {
                line_number += 1;
                if line.to_lowercase().contains(&needle) {
                    matched = Some((line_number, truncate_snippet(line.trim())));
                    break;
                }
            }
            let Some((line, snippet)) = matched else {
                continue;
            };
            hits.push(WorkspaceFileSearchHit {
                path: relative_path,
                name,
                kind: WorkspaceFileSearchKind::Content,
                line: Some(line),
                snippet,
            });
        }
        subdirs.reverse();
        for item in subdirs {
            pending_dirs.push(item);
        }
    }

    hits.sort_by(|left, right| {
        search_kind_rank(left.kind)
            .cmp(&search_kind_rank(right.kind))
            .then_with(|| left.path.cmp(&right.path))
            .then_with(|| left.line.cmp(&right.line))
    });
    Ok(WorkspaceFileSearchResult {
        items: hits,
        truncated,
    })
}

// 文件名命中排在内容命中之前。
fn search_kind_rank(kind: WorkspaceFileSearchKind) -> u8 {
    match kind {
        WorkspaceFileSearchKind::Name => 0,
        WorkspaceFileSearchKind::Content => 1,
    }
}

// 截取内容命中行片段，超长时保留前缀并追加省略号。
fn truncate_snippet(line: &str) -> String {
    let mut snippet: String = line.chars().take(MAX_SEARCH_SNIPPET_CHARS).collect();
    if line.chars().count() > MAX_SEARCH_SNIPPET_CHARS {
        snippet.push('…');
    }
    snippet
}
