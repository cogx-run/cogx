//! 导入落位辅助：把候选插件复制到工作区缓存临时目录，再原子搬入 `plugins/`，失败时回滚。

use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::PluginName;
use crate::error::CogxError;

use super::CandidateSource;
use super::ImportCandidate;
use super::ImportedPlugin;

/// 回滚本次导入已写入的插件目录与名字占位，保证失败时工作区保持原样。
pub(super) fn rollback_import(
    written_dirs: &[PathBuf],
    records: &[ImportedPlugin],
    taken: &mut BTreeSet<String>,
) {
    for directory in written_dirs {
        let _ = fs::remove_dir_all(directory);
    }
    for record in records {
        taken.remove(record.plugin_name.as_str());
    }
}

/// 先把候选内容复制到工作区缓存临时目录，再同卷 rename 到 plugins 目录，避免半截目录。
///
/// 单 HTML 文件在临时目录里落成 `index.html`；目标目录已存在时直接报错，不覆盖。
pub(super) fn stage_and_place_plugin(
    candidate: &ImportCandidate,
    plugin_name: &PluginName,
    temp_root: &Path,
    plugins_root: &Path,
) -> anyhow::Result<PathBuf> {
    fs::create_dir_all(temp_root).map_err(|error| {
        CogxError::internal(format!("failed to create import temp directory: {error}"))
    })?;
    let temp_plugin = temp_root.join(plugin_name.as_str());
    if path_exists(&temp_plugin)? {
        fs::remove_dir_all(&temp_plugin).map_err(|error| {
            CogxError::internal(format!("failed to reset import temp plugin: {error}"))
        })?;
    }
    match &candidate.source {
        CandidateSource::Directory(source_dir) => {
            copy_directory_tree(source_dir, &temp_plugin)?;
        }
        CandidateSource::SingleHtml(html_path) => {
            fs::create_dir_all(&temp_plugin).map_err(|error| {
                CogxError::internal(format!("failed to create plugin temp directory: {error}"))
            })?;
            fs::copy(html_path, temp_plugin.join("index.html")).map_err(|error| {
                CogxError::internal(format!("failed to stage html entry file: {error}"))
            })?;
        }
    }
    fs::create_dir_all(plugins_root).map_err(|error| {
        CogxError::internal(format!(
            "failed to create workspace plugins directory: {error}"
        ))
    })?;
    let target = plugins_root.join(plugin_name.as_str());
    if path_exists(&target)? {
        return Err(CogxError::invalid_argument(format!(
            "plugin directory already exists: {}",
            plugin_name.as_str()
        ))
        .into());
    }
    fs::rename(&temp_plugin, &target).map_err(|error| {
        CogxError::internal(format!("failed to move plugin into workspace: {error}"))
    })?;
    Ok(target)
}

// 判断路径是否存在（含损坏软链），用于避免覆盖已有目标。
fn path_exists(path: &Path) -> anyhow::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(CogxError::internal(format!("failed to inspect path: {error}")).into()),
    }
}

// 递归复制插件目录：拒绝符号链接与特殊文件，按名称排序保证结果稳定。
fn copy_directory_tree(source: &Path, target: &Path) -> anyhow::Result<()> {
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
