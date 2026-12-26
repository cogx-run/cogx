//! 单层目录列表的公共实现：插件存储与工作区资源管理器共用同一套校验、过滤与排序规则。

use cogx_fs as fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::error::CogxError;
use crate::file::is_hidden_name;
use crate::file::resolve_within_root;
use crate::file::validate_relative_path;

use super::StorageEntry;

/// 单层列目录：跳过隐藏项与符号链接、按路径排序并按上限截断。
///
/// `allow` 对每个子项判定是否可见（工作区文件用来过滤未授权目录，存储传恒真）。
pub(crate) fn list_entries(
    root: &Path,
    base_path: &str,
    max_entries: usize,
    allow: &dyn Fn(&Path, &str) -> bool,
) -> anyhow::Result<(Vec<StorageEntry>, bool)> {
    let base_path = if base_path.is_empty() {
        String::new()
    } else {
        validate_relative_path(base_path)?
    };
    list_entries_raw(root, &base_path, max_entries, false, allow)
}

/// 单层列目录的原始实现：由调用方完成路径校验并决定是否包含 `.` 开头条目。
///
/// 插件存储与工作区文件走隐藏过滤；工作区资源管理器需要展示点开头目录，传 `include_hidden = true`。
pub(crate) fn list_entries_raw(
    root: &Path,
    base_path: &str,
    max_entries: usize,
    include_hidden: bool,
    allow: &dyn Fn(&Path, &str) -> bool,
) -> anyhow::Result<(Vec<StorageEntry>, bool)> {
    let target = if base_path.is_empty() {
        root.to_path_buf()
    } else {
        let resolved = resolve_within_root(root, base_path)?;
        match fs::symlink_metadata(&resolved) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Ok((Vec::new(), false));
                }
                if !metadata.is_dir() {
                    return Err(
                        CogxError::invalid_argument("list target is not a directory").into(),
                    );
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok((Vec::new(), false)),
            Err(error) => {
                return Err(
                    CogxError::internal(format!("failed to inspect list target: {error}")).into(),
                );
            }
        }
        resolved
    };
    let entries = match fs::read_dir(&target) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok((Vec::new(), false)),
        Err(error) => {
            return Err(CogxError::internal(format!("failed to list directory: {error}")).into());
        }
    };
    let mut items: Vec<StorageEntry> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let file_name = match entry.file_name().into_string() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !include_hidden && is_hidden_name(&file_name) {
            continue;
        }
        let file_type = match entry.file_type() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if file_type.is_symlink() {
            continue;
        }
        let child_path = target.join(&file_name);
        if !allow(&child_path, &file_name) {
            continue;
        }
        let entry_path = if base_path.is_empty() {
            file_name
        } else {
            format!("{base_path}/{file_name}")
        };
        if file_type.is_dir() {
            items.push(StorageEntry {
                path: entry_path,
                is_directory: true,
                size: None,
                modified: None,
            });
        } else if file_type.is_file() {
            let metadata = entry.metadata().ok();
            let size = metadata.as_ref().map(|value| value.len());
            let modified = metadata
                .and_then(|value| value.modified().ok())
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| i64::try_from(duration.as_millis()).unwrap_or(i64::MAX));
            items.push(StorageEntry {
                path: entry_path,
                is_directory: false,
                size,
                modified,
            });
        }
    }
    items.sort_by(|left, right| left.path.cmp(&right.path));
    let truncated = items.len() > max_entries;
    items.truncate(max_entries);
    Ok((items, truncated))
}
