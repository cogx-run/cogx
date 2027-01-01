//! 工作区资源管理器与只读文件预览：列目录不隐藏点开头条目，读取内容按类型给出基础预览。
//!
//! 与插件文件服务不同：这里不做插件授权判定，只按工作区根做路径越界与符号链接防护。

use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use base64::Engine;
use cogx_fs as fs;

use crate::contract::WorkspaceFileEntry;
use crate::contract::WorkspaceFileListResult;
use crate::contract::WorkspaceFilePreviewKind;
use crate::contract::WorkspaceFilePreviewResult;
use crate::contract::WorkspaceFileSearchHit;
use crate::contract::WorkspaceFileSearchKind;
use crate::contract::WorkspaceFileSearchResult;
use crate::error::CogxError;
use crate::file::resolve_within_root;
use crate::file::validate_explorer_relative_path;
use crate::storage::MAX_STORAGE_LIST_ENTRIES;
use crate::storage::list_entries_raw;

/// 只读预览允许的最大文件字节数：2 MB。
pub const MAX_PREVIEW_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// 音视频预览允许的最大文件字节数：16 MB。
pub const MAX_PREVIEW_MEDIA_BYTES: u64 = 16 * 1024 * 1024;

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

/// 图片扩展名与 MIME 类型映射。
const IMAGE_TYPES: [(&str, &str); 9] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("bmp", "image/bmp"),
    ("ico", "image/x-icon"),
    ("svg", "image/svg+xml"),
    ("avif", "image/avif"),
];

/// 音频扩展名与 MIME 类型映射。
const AUDIO_TYPES: [(&str, &str); 6] = [
    ("mp3", "audio/mpeg"),
    ("wav", "audio/wav"),
    ("ogg", "audio/ogg"),
    ("m4a", "audio/mp4"),
    ("flac", "audio/flac"),
    ("aac", "audio/aac"),
];

/// 视频扩展名与 MIME 类型映射。
const VIDEO_TYPES: [(&str, &str); 4] = [
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
    ("ogv", "video/ogg"),
    ("mov", "video/quicktime"),
];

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

/// 在工作区目录内新建空文件，返回新建文件条目。
///
/// 路径按资源管理器规则校验（允许点开头的名字，拒绝空段、`.`、`..` 与非法字符）；
/// 父目录必须已经存在且是目录，目标已存在时拒绝；用 `create_new` 创建避免并发覆盖。
pub fn create_workspace_file(root: &Path, relative: &str) -> anyhow::Result<WorkspaceFileEntry> {
    let validated = validate_explorer_relative_path(relative)?;
    let canonical_root = fs::canonicalize(root).map_err(|error| {
        CogxError::internal(format!("failed to resolve workspace root: {error}"))
    })?;
    let resolved = resolve_within_root(&canonical_root, &validated)?;
    let parent = resolved
        .parent()
        .ok_or_else(|| CogxError::invalid_argument("workspace path has no parent directory"))?;
    match fs::metadata(parent) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(_) => {
            return Err(
                CogxError::invalid_argument("workspace parent path is not a directory").into(),
            );
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(CogxError::not_found("workspace parent directory not found").into());
        }
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to inspect workspace parent directory: {error}"
            ))
            .into());
        }
    }
    // 先显式判存在：Windows 的 CREATE_NEW 撞上已存在目录会返回 ACCESS_DENIED 而不是 AlreadyExists。
    if fs::symlink_metadata(&resolved).is_ok() {
        return Err(CogxError::invalid_argument("workspace path already exists").into());
    }
    let mut options = fs::open_options();
    options.write(true).create_new(true);
    match options.open(&resolved) {
        Ok(file) => drop(file),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            return Err(CogxError::invalid_argument("workspace path already exists").into());
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(CogxError::not_found("workspace parent directory not found").into());
        }
        Err(error) => {
            return Err(
                CogxError::internal(format!("failed to create workspace file: {error}")).into(),
            );
        }
    }
    let metadata = fs::metadata(&resolved).ok();
    let modified = metadata.as_ref().and_then(modified_millis);
    let name = validated
        .rsplit('/')
        .next()
        .unwrap_or(validated.as_str())
        .to_string();
    Ok(WorkspaceFileEntry {
        path: validated,
        name,
        is_directory: false,
        size: Some(0),
        modified,
    })
}

// 把文件修改时间转成 Unix 毫秒；读取失败返回 None，不影响创建结果。
fn modified_millis(metadata: &fs::Metadata) -> Option<i64> {
    let modified = metadata.modified().ok()?;
    let duration = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
}

/// 校验并解析工作区内的相对路径：返回规范根下的绝对路径、规范化相对路径与目标大小。
///
/// `require_file` 为真时拒绝目录；宿主与核心的预览、打开与查找共用这一套边界校验。
pub fn resolve_workspace_entry(
    root: &Path,
    relative: &str,
    require_file: bool,
) -> anyhow::Result<(PathBuf, String, u64)> {
    let validated = validate_explorer_relative_path(relative)?;
    let canonical_root = fs::canonicalize(root).map_err(|error| {
        CogxError::internal(format!("failed to resolve workspace root: {error}"))
    })?;
    let resolved = resolve_within_root(&canonical_root, &validated)?;
    let metadata = match fs::metadata(&resolved) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(CogxError::not_found("workspace file not found").into());
        }
        Err(error) => {
            return Err(
                CogxError::internal(format!("failed to inspect workspace file: {error}")).into(),
            );
        }
    };
    if require_file && !metadata.is_file() {
        return Err(CogxError::invalid_argument("workspace path is not a file").into());
    }
    Ok((resolved, validated, metadata.len()))
}

// 校验并解析工作区文件：返回规范根下的绝对路径、规范化相对路径与文件大小。
fn resolve_workspace_file(root: &Path, relative: &str) -> anyhow::Result<(PathBuf, String, u64)> {
    resolve_workspace_entry(root, relative, true)
}

/// 仅校验工作区文件并返回占位预览（不读取内容），供关闭内置预览的规则使用。
pub fn unsupported_workspace_preview(
    root: &Path,
    relative: &str,
) -> anyhow::Result<WorkspaceFilePreviewResult> {
    let (_, _, size) = resolve_workspace_file(root, relative)?;
    Ok(WorkspaceFilePreviewResult {
        kind: WorkspaceFilePreviewKind::Unsupported,
        content: String::new(),
        size,
        openers: Vec::new(),
    })
}

/// 读取工作区文件预览：图片与音视频转 data URL，文本按 UTF-8 返回，其余或超大文件返回占位类型。
pub fn read_workspace_preview(
    root: &Path,
    relative: &str,
) -> anyhow::Result<WorkspaceFilePreviewResult> {
    let (resolved, validated, size) = resolve_workspace_file(root, relative)?;
    let media = media_type_for_path(&validated);
    let limit = if media.is_some() {
        MAX_PREVIEW_MEDIA_BYTES
    } else {
        MAX_PREVIEW_FILE_BYTES
    };
    if size > limit {
        return Ok(WorkspaceFilePreviewResult {
            kind: WorkspaceFilePreviewKind::Unsupported,
            content: String::new(),
            size,
            openers: Vec::new(),
        });
    }
    let bytes = fs::read(&resolved).map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            anyhow::Error::from(CogxError::not_found("workspace file not found"))
        } else {
            anyhow::Error::from(CogxError::internal(format!(
                "failed to read workspace file: {error}"
            )))
        }
    })?;
    if let Some((kind, mime)) = media {
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        return Ok(WorkspaceFilePreviewResult {
            kind,
            content: format!("data:{mime};base64,{encoded}"),
            size,
            openers: Vec::new(),
        });
    }
    match String::from_utf8(bytes) {
        Ok(text) => {
            let kind = if is_html_path(&validated) {
                WorkspaceFilePreviewKind::Html
            } else {
                WorkspaceFilePreviewKind::Text
            };
            Ok(WorkspaceFilePreviewResult {
                kind,
                content: text,
                size,
                openers: Vec::new(),
            })
        }
        Err(_) => Ok(WorkspaceFilePreviewResult {
            kind: WorkspaceFilePreviewKind::Unsupported,
            content: String::new(),
            size,
            openers: Vec::new(),
        }),
    }
}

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

// 按扩展名判断是否为 HTML 文件（.html / .htm）。
fn is_html_path(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let Some((_, extension)) = name.rsplit_once('.') else {
        return false;
    };
    matches!(extension.to_ascii_lowercase().as_str(), "html" | "htm")
}

// 按扩展名判断图片、音频或视频类型；非媒体返回 None。
fn media_type_for_path(path: &str) -> Option<(WorkspaceFilePreviewKind, &'static str)> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name.rsplit_once('.')?.1.to_ascii_lowercase();
    for (ext, mime) in IMAGE_TYPES {
        if ext == extension {
            return Some((WorkspaceFilePreviewKind::Image, mime));
        }
    }
    for (ext, mime) in AUDIO_TYPES {
        if ext == extension {
            return Some((WorkspaceFilePreviewKind::Audio, mime));
        }
    }
    for (ext, mime) in VIDEO_TYPES {
        if ext == extension {
            return Some((WorkspaceFilePreviewKind::Video, mime));
        }
    }
    None
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
