//! 工作区资源管理器与只读文件预览：列目录不隐藏点开头条目，读取内容按类型给出基础预览。
//!
//! 与插件文件服务不同：这里不做插件授权判定，只按工作区根做路径越界与符号链接防护。

use std::io::ErrorKind;
use std::path::Path;

use base64::Engine;
use cogx_fs as fs;

use crate::contract::WorkspaceFileEntry;
use crate::contract::WorkspaceFileListResult;
use crate::contract::WorkspaceFilePreviewKind;
use crate::contract::WorkspaceFilePreviewResult;
use crate::error::CogxError;
use crate::file::resolve_within_root;
use crate::file::validate_explorer_relative_path;
use crate::storage::MAX_STORAGE_LIST_ENTRIES;
use crate::storage::list_entries_raw;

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
            kind: WorkspaceFilePreviewKind::Unsupported,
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
            kind: WorkspaceFilePreviewKind::Image,
            content: format!("data:{mime};base64,{encoded}"),
            size,
        });
    }
    match String::from_utf8(bytes) {
        Ok(text) => Ok(WorkspaceFilePreviewResult {
            kind: WorkspaceFilePreviewKind::Text,
            content: text,
            size,
        }),
        Err(_) => Ok(WorkspaceFilePreviewResult {
            kind: WorkspaceFilePreviewKind::Unsupported,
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
    use super::MAX_PREVIEW_FILE_BYTES;
    use super::WorkspaceFilePreviewKind;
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
        assert_eq!(text.kind, WorkspaceFilePreviewKind::Text);
        assert_eq!(text.content, "text");
        let image = read_workspace_preview(&root, "pixel.png")?;
        assert_eq!(image.kind, WorkspaceFilePreviewKind::Image);
        assert!(image.content.starts_with("data:image/png;base64,"));
        let binary = read_workspace_preview(&root, "blob.bin")?;
        assert_eq!(binary.kind, WorkspaceFilePreviewKind::Unsupported);
        assert!(binary.content.is_empty());

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：目录在前按名称排序；超大文件、非 UTF-8 文本返回占位；目录读取与非法路径报错。
    #[test]
    fn handles_oversized_binary_and_invalid_paths() -> anyhow::Result<()> {
        let root = create_temp_root("explorer-limits")?;
        fs::create_dir_all(root.join("dir"))?;
        fs::create_dir_all(root.join("zeta"))?;
        let big = vec![b'a'; (MAX_PREVIEW_FILE_BYTES + 1) as usize];
        fs::write(root.join("big.txt"), &big)?;
        fs::write(root.join("bad.bin"), [0xffu8, 0xfe])?;
        fs::write(root.join("a.txt"), "a")?;
        fs::write(root.join("b.txt"), "b")?;

        let listed = list_workspace_entries(&root, "")?;
        let names: Vec<String> = listed
            .entries
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
        assert_eq!(
            names,
            vec!["dir", "zeta", "a.txt", "b.txt", "bad.bin", "big.txt"]
        );

        let oversized = read_workspace_preview(&root, "big.txt")?;
        assert_eq!(oversized.kind, WorkspaceFilePreviewKind::Unsupported);
        assert!(oversized.content.is_empty());
        assert_eq!(oversized.size, MAX_PREVIEW_FILE_BYTES + 1);

        let invalid_utf8 = read_workspace_preview(&root, "bad.bin")?;
        assert_eq!(invalid_utf8.kind, WorkspaceFilePreviewKind::Unsupported);

        assert!(read_workspace_preview(&root, "dir").is_err());
        assert!(read_workspace_preview(&root, "../escape").is_err());
        assert!(read_workspace_preview(&root, "/etc/passwd").is_err());
        assert!(list_workspace_entries(&root, "/etc").is_err());
        assert!(list_workspace_entries(&root, "a//b").is_err());

        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：列目录跳过符号链接，避免通过链接越界访问。
    #[cfg(unix)]
    #[test]
    fn skips_symlinks_in_listing() -> anyhow::Result<()> {
        let root = create_temp_root("explorer-symlink")?;
        fs::write(root.join("a.txt"), "a")?;
        std::os::unix::fs::symlink(root.join("a.txt"), root.join("link.txt"))?;
        let listed = list_workspace_entries(&root, "")?;
        let names: Vec<String> = listed
            .entries
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
        assert_eq!(names, vec!["a.txt".to_string()]);
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
