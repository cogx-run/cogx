//! 工作区资源管理器与只读文件预览：列目录不隐藏点开头条目，读取内容按类型给出基础预览。
//!
//! 与插件文件服务不同：这里不做插件授权判定，只按工作区根做路径越界与符号链接防护。

use std::io::ErrorKind;
use std::path::Path;
use std::time::UNIX_EPOCH;

use base64::Engine;
use cogx_fs as fs;

use crate::contract::WorkspaceFileEntry;
use crate::contract::WorkspaceFileListResult;
use crate::contract::WorkspaceFilePreviewResult;
use crate::error::CogxError;
use crate::file::resolve_within_root;
use crate::file::validate_explorer_relative_path;
use crate::storage::MAX_STORAGE_LIST_ENTRIES;

/// 只读预览允许的最大文件字节数：2 MB。
pub const MAX_PREVIEW_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// 图片扩展名与 MIME 类型映射。
const IMAGE_TYPES: [(&str, &str); 8] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("bmp", "image/bmp"),
    ("ico", "image/x-icon"),
    ("svg", "image/svg+xml"),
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
    let target = if base_path.is_empty() {
        canonical_root
    } else {
        let resolved = resolve_within_root(&canonical_root, &base_path)?;
        match fs::symlink_metadata(&resolved) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(
                        CogxError::invalid_argument("symlink directory is not supported").into(),
                    );
                }
                if !metadata.is_dir() {
                    return Err(
                        CogxError::invalid_argument("list target is not a directory").into(),
                    );
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(CogxError::not_found("workspace directory not found").into());
            }
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect workspace directory: {error}"
                ))
                .into());
            }
        }
        resolved
    };
    let entries = match fs::read_dir(&target) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(CogxError::not_found("workspace directory not found").into());
        }
        Err(error) => {
            return Err(CogxError::internal(format!("failed to list directory: {error}")).into());
        }
    };
    let mut items: Vec<WorkspaceFileEntry> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let name = match entry.file_name().into_string() {
            Ok(value) => value,
            Err(_) => continue,
        };
        let file_type = match entry.file_type() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if file_type.is_symlink() {
            continue;
        }
        let entry_path = if base_path.is_empty() {
            name.clone()
        } else {
            format!("{base_path}/{name}")
        };
        if file_type.is_dir() {
            items.push(WorkspaceFileEntry {
                path: entry_path,
                name,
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
            items.push(WorkspaceFileEntry {
                path: entry_path,
                name,
                is_directory: false,
                size,
                modified,
            });
        }
    }
    items.sort_by(|left, right| {
        right
            .is_directory
            .cmp(&left.is_directory)
            .then_with(|| left.name.cmp(&right.name))
    });
    let truncated = items.len() > MAX_STORAGE_LIST_ENTRIES;
    items.truncate(MAX_STORAGE_LIST_ENTRIES);
    Ok(WorkspaceFileListResult {
        entries: items,
        truncated,
    })
}

/// 读取工作区文件预览：文本按 UTF-8 纯文本返回，图片转 data URL，其余或超大文件返回占位类型。
pub fn read_workspace_preview(
    root: &Path,
    relative: &str,
) -> anyhow::Result<WorkspaceFilePreviewResult> {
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
    if !metadata.is_file() {
        return Err(CogxError::invalid_argument("workspace path is not a file").into());
    }
    let size = metadata.len();
    if size > MAX_PREVIEW_FILE_BYTES {
        return Ok(WorkspaceFilePreviewResult {
            kind: "unsupported".to_string(),
            content: String::new(),
            size,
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
    if let Some((_, mime)) = image_type_for_path(&validated) {
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        return Ok(WorkspaceFilePreviewResult {
            kind: "image".to_string(),
            content: format!("data:{mime};base64,{encoded}"),
            size,
        });
    }
    match String::from_utf8(bytes) {
        Ok(text) => Ok(WorkspaceFilePreviewResult {
            kind: "text".to_string(),
            content: text,
            size,
        }),
        Err(_) => Ok(WorkspaceFilePreviewResult {
            kind: "unsupported".to_string(),
            content: String::new(),
            size,
        }),
    }
}

// 按扩展名判断图片类型；非图片返回 None。
fn image_type_for_path(path: &str) -> Option<(&'static str, &'static str)> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name.rsplit_once('.')?.1.to_ascii_lowercase();
    for (ext, mime) in IMAGE_TYPES {
        if ext == extension {
            return Some((ext, mime));
        }
    }
    None
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::list_workspace_entries;
    use super::read_workspace_preview;
    use crate::test_support::create_temp_root;
    use cogx_fs as fs;

    // 覆盖：列目录不隐藏点开头目录、越界路径拒绝，文本/图片/二进制预览分类正确。
    #[test]
    fn lists_dot_directories_and_previews_files() -> anyhow::Result<()> {
        let root = create_temp_root("explorer-list")?;
        fs::create_dir_all(root.join(".hidden"))?;
        fs::write(root.join("readme.md"), "hello")?;
        fs::write(root.join("a.txt"), "text")?;
        fs::write(root.join("pixel.png"), [0x89u8, 0x50, 0x4e, 0x47])?;
        fs::write(root.join("blob.bin"), [0xffu8, 0xfe])?;

        let listed = list_workspace_entries(&root, "")?;
        assert!(!listed.truncated);
        assert_eq!(listed.entries[0].name, ".hidden");
        assert!(listed.entries[0].is_directory);
        assert_eq!(listed.entries[1].name, "a.txt");

        let hidden = list_workspace_entries(&root, ".hidden")?;
        assert!(hidden.entries.is_empty());
        assert!(list_workspace_entries(&root, "../escape").is_err());

        let text = read_workspace_preview(&root, "a.txt")?;
        assert_eq!(text.kind, "text");
        assert_eq!(text.content, "text");
        let image = read_workspace_preview(&root, "pixel.png")?;
        assert_eq!(image.kind, "image");
        assert!(image.content.starts_with("data:image/png;base64,"));
        let binary = read_workspace_preview(&root, "blob.bin")?;
        assert_eq!(binary.kind, "unsupported");
        assert!(binary.content.is_empty());

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
