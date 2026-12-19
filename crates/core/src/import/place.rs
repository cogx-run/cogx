//! 导入落位辅助：把候选插件直接复制到工作区 `plugins/`，失败时清理半成品并回滚已写入项。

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

/// 把候选内容从全局缓存源直接复制到 `plugins/<插件名>`，不经过工作区临时目录。
///
/// 单 HTML 文件在目标目录里落成 `index.html`；目标目录已存在时直接报错，不覆盖；
/// 复制中途失败会清理半成品目录，避免把半截插件留在工作区。
pub(super) fn stage_and_place_plugin(
    candidate: &ImportCandidate,
    plugin_name: &PluginName,
    plugins_root: &Path,
) -> anyhow::Result<PathBuf> {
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
    let copy_result = match &candidate.source {
        CandidateSource::Directory(source_dir) => copy_directory_tree(source_dir, &target),
        CandidateSource::SingleHtml(html_path) => copy_single_html(html_path, &target),
    };
    if let Err(error) = copy_result {
        let _ = fs::remove_dir_all(&target);
        return Err(error);
    }
    Ok(target)
}

// 单 HTML 候选直接落成目标目录里的 index.html。
fn copy_single_html(html_path: &Path, target: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(target).map_err(|error| {
        CogxError::internal(format!("failed to create plugin directory: {error}"))
    })?;
    fs::copy(html_path, target.join("index.html"))
        .map_err(|error| CogxError::internal(format!("failed to copy html entry file: {error}")))?;
    Ok(())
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
