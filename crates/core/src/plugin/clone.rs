//! 插件克隆：把工作区里的插件源码复制成追号后的新本地插件目录，可选复制存储数据。
//!
//! 新插件标识固定为 `local.<追号名>`；授权、配置与窗口状态不在此处理，始终从零开始。

use cogx_fs as fs;
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::ErrorCode;
use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::error::CogxError;
use crate::file::copy_directory_tree;

use super::clean::resolve_unique_plugin_name;

/// 克隆结果：新插件名、源码目录与可选的数据目录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClonedPlugin {
    /// 追号后的新插件名。
    pub plugin_name: PluginName,
    /// 新插件源码目录。
    pub directory: PathBuf,
    /// 复制了数据时的新存储目录；未复制数据或原插件没有数据时为空。
    pub storage_directory: Option<PathBuf>,
}

/// 克隆插件：把 `source_directory` 复制到 `plugins_root/<追号名>`，标识固定为 `local.<追号名>`。
///
/// `taken` 是工作区当前已占用的插件名集合；函数同时避开 `plugins_root` 与 `storage_root`
/// 下同名的已有目录。`copy_data` 为真且原插件存在 `storage_root/<原插件标识>/` 时复制数据目录；
/// 复制失败会清理本次创建的目标目录。
pub fn clone_plugin(
    source_id: &PluginId,
    source_directory: &Path,
    plugins_root: &Path,
    storage_root: &Path,
    taken: &BTreeSet<String>,
    copy_data: bool,
) -> anyhow::Result<ClonedPlugin> {
    let source = source_id.source()?;
    if source.is_built_in() {
        return Err(
            CogxError::new(ErrorCode::NotSupported, "built-in plugin cannot be cloned").into(),
        );
    }
    let source_name = source_id.plugin_name()?;
    inspect_source_directory(source_directory)?;
    let new_name = resolve_clone_name(&source_name, plugins_root, storage_root, taken);
    let new_plugin_name = PluginName::parse(&new_name)?;
    let target = plugins_root.join(new_plugin_name.as_str());
    if let Err(error) = copy_directory_tree(source_directory, &target) {
        let _ = fs::remove_dir_all(&target);
        return Err(error);
    }
    let mut storage_directory: Option<PathBuf> = None;
    if copy_data {
        match copy_storage_data(source_id, storage_root, &new_plugin_name) {
            Ok(Some(target_storage)) => storage_directory = Some(target_storage),
            Ok(None) => {}
            Err(error) => {
                let _ = fs::remove_dir_all(&target);
                return Err(error);
            }
        }
    }
    Ok(ClonedPlugin {
        plugin_name: new_plugin_name,
        directory: target,
        storage_directory,
    })
}

// 校验插件源码目录存在且是真实目录，拒绝软链与普通文件。
fn inspect_source_directory(source_directory: &Path) -> anyhow::Result<()> {
    let metadata = match fs::symlink_metadata(source_directory) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(CogxError::not_found("plugin source directory not found").into());
        }
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to inspect plugin source directory: {error}"
            ))
            .into());
        }
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(CogxError::invalid_argument("plugin source directory is invalid").into());
    }
    Ok(())
}

// 在当前已占用名字里为克隆副本追号；源插件名、源码目录与 local 存储目录都算占用。
fn resolve_clone_name(
    source_name: &PluginName,
    plugins_root: &Path,
    storage_root: &Path,
    taken: &BTreeSet<String>,
) -> String {
    let mut occupied: BTreeSet<String> = taken.clone();
    occupied.insert(source_name.as_str().to_string());
    collect_occupied_names(plugins_root, None, &mut occupied);
    collect_occupied_names(storage_root, Some(SourceId::LOCAL), &mut occupied);
    resolve_unique_plugin_name(source_name.as_str(), &occupied)
}

// 把目录下已有条目名加入占用集合；带来源前缀时只取去掉 `local.` 后的插件名。
fn collect_occupied_names(
    directory: &Path,
    strip_source: Option<&str>,
    occupied: &mut BTreeSet<String>,
) {
    let entries = match fs::read_dir(directory) {
        Ok(value) => value,
        Err(_) => return,
    };
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let name = entry.file_name().to_string_lossy().to_string();
        match strip_source {
            Some(source) => {
                let prefix = format!("{source}.");
                if let Some(rest) = name.strip_prefix(&prefix)
                    && !rest.is_empty()
                {
                    occupied.insert(rest.to_string());
                }
            }
            None => {
                occupied.insert(name);
            }
        }
    }
}

// 复制原插件的存储目录到新标识目录；原插件没有数据目录时返回 None，失败清理半成品。
fn copy_storage_data(
    source_id: &PluginId,
    storage_root: &Path,
    new_plugin_name: &PluginName,
) -> anyhow::Result<Option<PathBuf>> {
    let source_storage = storage_root.join(source_id.as_str());
    let metadata = match fs::symlink_metadata(&source_storage) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to inspect plugin storage directory: {error}"
            ))
            .into());
        }
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(CogxError::invalid_argument("plugin storage directory is invalid").into());
    }
    let new_source = SourceId::local();
    let new_plugin_id = PluginId::from_parts(&new_source, new_plugin_name);
    let target_storage = storage_root.join(new_plugin_id.as_str());
    if let Err(error) = copy_directory_tree(&source_storage, &target_storage) {
        let _ = fs::remove_dir_all(&target_storage);
        return Err(error);
    }
    Ok(Some(target_storage))
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
