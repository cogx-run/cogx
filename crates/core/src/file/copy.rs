//! 目录树复制：递归复制真实目录与文件，拒绝符号链接与特殊文件。

use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;

use crate::error::CogxError;

/// 递归复制目录树：拒绝符号链接与特殊文件，按名称排序保证结果稳定。
pub fn copy_directory_tree(source: &Path, target: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(target).map_err(|error| {
        CogxError::internal(format!("failed to create plugin directory: {error}"))
    })?;
    let entries = fs::read_dir(source).map_err(|error| {
        CogxError::internal(format!("failed to read plugin source directory: {error}"))
    })?;
    let mut items: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| {
            CogxError::internal(format!("failed to read plugin source entry: {error}"))
        })?;
        let name = entry.file_name().to_string_lossy().to_string();
        items.push((name, entry.path()));
    }
    items.sort_by(|left, right| left.0.cmp(&right.0));
    for (name, path) in items {
        let metadata = fs::symlink_metadata(&path).map_err(|error| {
            CogxError::internal(format!("failed to inspect plugin source entry: {error}"))
        })?;
        if metadata.file_type().is_symlink() {
            return Err(
                CogxError::invalid_argument("symlink is not allowed in plugin directory").into(),
            );
        }
        let destination = target.join(&name);
        if metadata.is_dir() {
            copy_directory_tree(&path, &destination)?;
            continue;
        }
        if metadata.is_file() {
            fs::copy(&path, &destination).map_err(|error| {
                CogxError::internal(format!("failed to copy plugin file {name}: {error}"))
            })?;
            continue;
        }
        return Err(
            CogxError::invalid_argument("unsupported file type in plugin directory").into(),
        );
    }
    Ok(())
}
