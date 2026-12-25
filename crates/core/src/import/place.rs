//! 导入落位辅助：把候选插件直接复制到工作区 `plugins/`，失败时清理半成品并回滚已写入项。

use cogx_fs as fs;
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::PluginName;
use crate::error::CogxError;
use crate::file::DirectoryRollback;
use crate::file::copy_directory_tree;

use super::CandidateSource;
use super::ImportCandidate;
use super::ImportedPlugin;
use super::ImportedTheme;

/// 回滚本次导入已写入的资源目录与名字占位，保证失败时工作区保持原样。
pub(super) fn rollback_import(
    written_dirs: &[PathBuf],
    plugins: &[ImportedPlugin],
    themes: &[ImportedTheme],
    taken: &mut BTreeSet<String>,
    taken_themes: &mut BTreeSet<String>,
) {
    for directory in written_dirs {
        let _ = fs::remove_dir_all(directory);
    }
    for record in plugins {
        taken.remove(record.plugin_name.as_str());
    }
    for theme in themes {
        taken_themes.remove(theme.theme_name.as_str());
    }
}

/// 把候选内容从全局缓存源直接复制到目标存储根目录下的 `<资源名>`，不经过工作区临时目录。
///
/// 单 HTML 文件在目标目录里落成 `index.html`；目标目录已存在时直接报错，不覆盖；
/// 复制中途失败会清理半成品目录，避免把半截资源留在工作区。
pub(super) fn stage_and_place_candidate(
    candidate: &ImportCandidate,
    target_name: &PluginName,
    target_root: &Path,
    title_override: Option<&str>,
) -> anyhow::Result<PathBuf> {
    fs::create_dir_all(target_root).map_err(|error| {
        CogxError::internal(format!(
            "failed to create workspace import directory: {error}"
        ))
    })?;
    let target = target_root.join(target_name.as_str());
    if path_exists(&target)? {
        return Err(CogxError::invalid_argument(format!(
            "import directory already exists: {}",
            target_name.as_str()
        ))
        .into());
    }
    let mut rollback = DirectoryRollback::new();
    rollback.track(target.clone());
    let copy_result = match &candidate.source {
        CandidateSource::Directory(source_dir) => copy_directory_tree(source_dir, &target),
        CandidateSource::SingleHtml(html_path) => {
            copy_single_html(html_path, &target, title_override)
        }
    };
    copy_result?;
    rollback.commit();
    Ok(target)
}

// 单 HTML 候选直接落成目标目录里的 index.html；有标题覆写时先由 Rust 改写标题再落盘。
fn copy_single_html(
    html_path: &Path,
    target: &Path,
    title_override: Option<&str>,
) -> anyhow::Result<()> {
    fs::create_dir_all(target).map_err(|error| {
        CogxError::internal(format!("failed to create plugin directory: {error}"))
    })?;
    let destination = target.join("index.html");
    if let Some(title) = title_override {
        let bytes = fs::read(html_path).map_err(|error| {
            CogxError::internal(format!("failed to read html entry file: {error}"))
        })?;
        let rewritten = crate::plugin::meta::rewrite_index_title(&bytes, title)?;
        fs::write(&destination, rewritten).map_err(|error| {
            CogxError::internal(format!("failed to write html entry file: {error}"))
        })?;
        return Ok(());
    }
    fs::copy(html_path, destination)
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
