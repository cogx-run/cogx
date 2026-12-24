//! 残留数据扫描与清理：只看文件名反推工作区内的孤儿数据，并支持单类清理与一键清理。
//!
//! 扫描来源：`storage/<插件标识>/`、`auth/<插件标识>.json`、`config/<插件标识>.json`、
//! `backups/<插件标识>/`；减去收藏清单后得到待清理条目。所有删除都不跟随符号链接。

use cogx_fs as fs;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::PluginId;
use crate::contract::ResidualEntryView;
use crate::contract::ThemeBackupResidualView;
use crate::error::CogxError;
use crate::file::directory_stats;
use crate::theme::meta::parse_theme_id;
use crate::workspace::COGX_DIR_NAME;

/// 一键清理全部残留的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResidualCleanupOutcome {
    /// 实际释放的总字节数。
    pub freed_bytes: u64,
    /// 被清理过残留数据的插件数量。
    pub plugin_count: usize,
    /// 被清理的残留主题备份数量。
    pub theme_backup_count: usize,
}

/// 工作区残留扫描结果：插件残留条目与已删除主题的备份条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResidualScan {
    /// 插件残留条目。
    pub entries: Vec<ResidualEntryView>,
    /// 主题已不存在的备份目录条目。
    pub theme_backups: Vec<ThemeBackupResidualView>,
}

// 扫描累加过程中的临时条目，避免在多个来源循环里反复查表。
#[derive(Default)]
struct ScanBuilder {
    has_storage: bool,
    has_auth: bool,
    has_config: bool,
    has_backups: bool,
    size_bytes: u64,
}

/// 扫描工作区残留数据：只读目录与文件名，不读取内容。
///
/// `favorited` 是当前收藏清单的插件标识集合；`installed` 是本机有源码的插件标识集合。
pub fn scan_residuals(
    workspace_root: &Path,
    favorited: &BTreeSet<PluginId>,
    installed: &BTreeSet<PluginId>,
) -> anyhow::Result<ResidualScan> {
    let cogx_dir = workspace_root.join(COGX_DIR_NAME);
    let mut builders: BTreeMap<PluginId, ScanBuilder> = BTreeMap::new();

    let storage_root = cogx_dir.join("storage");
    for (plugin_id, path) in list_plugin_dirs(&storage_root)? {
        let builder = builders.entry(plugin_id).or_default();
        builder.has_storage = true;
        let (bytes, _) = directory_stats(&path)?;
        builder.size_bytes = builder.size_bytes.saturating_add(bytes);
    }

    let auth_root = cogx_dir.join("auth");
    collect_plugin_files(&auth_root, |plugin_id, size| {
        let builder = builders.entry(plugin_id.clone()).or_default();
        builder.has_auth = true;
        builder.size_bytes = builder.size_bytes.saturating_add(size);
    })?;

    let config_root = cogx_dir.join("config");
    collect_plugin_files(&config_root, |plugin_id, size| {
        let builder = builders.entry(plugin_id.clone()).or_default();
        builder.has_config = true;
        builder.size_bytes = builder.size_bytes.saturating_add(size);
    })?;

    let backups_root = cogx_dir.join("backups").join("plugins");
    for (plugin_id, path) in list_plugin_dirs(&backups_root)? {
        let builder = builders.entry(plugin_id).or_default();
        builder.has_backups = true;
        let (bytes, _) = directory_stats(&path)?;
        builder.size_bytes = builder.size_bytes.saturating_add(bytes);
    }

    let mut entries: Vec<ResidualEntryView> = Vec::new();
    for (plugin_id, builder) in builders {
        if favorited.contains(&plugin_id) {
            continue;
        }
        let source = plugin_id.source()?;
        let plugin_name = plugin_id.plugin_name()?;
        entries.push(ResidualEntryView {
            has_code: installed.contains(&plugin_id),
            plugin_id,
            plugin_name,
            source,
            has_storage: builder.has_storage,
            has_auth: builder.has_auth,
            has_config: builder.has_config,
            has_backups: builder.has_backups,
            size_bytes: builder.size_bytes,
        });
    }
    let theme_backups = scan_theme_backups(&cogx_dir)?;
    Ok(ResidualScan {
        entries,
        theme_backups,
    })
}

/// 删除插件的配置文件 `config/<plugin_id>.json`，返回释放字节数。
pub fn clear_config(workspace_root: &Path, plugin_id: &PluginId) -> anyhow::Result<u64> {
    let path = plugin_file_path(workspace_root, "config", plugin_id);
    remove_path_safely(&path)
}

/// 删除插件的整个存储目录 `storage/<plugin_id>/`，返回释放字节数。
pub fn clear_storage(workspace_root: &Path, plugin_id: &PluginId) -> anyhow::Result<u64> {
    let path = plugin_dir_path(workspace_root, "storage", plugin_id);
    remove_path_safely(&path)
}

/// 删除插件的授权文件 `auth/<plugin_id>.json`，返回释放字节数。
pub fn clear_auth(workspace_root: &Path, plugin_id: &PluginId) -> anyhow::Result<u64> {
    let path = plugin_file_path(workspace_root, "auth", plugin_id);
    remove_path_safely(&path)
}

/// 删除插件的备份目录 `backups/plugins/<plugin_id>/`，返回释放字节数。
pub fn clear_backups(workspace_root: &Path, plugin_id: &PluginId) -> anyhow::Result<u64> {
    let path = workspace_root
        .join(crate::workspace::COGX_DIR_NAME)
        .join("backups")
        .join("plugins")
        .join(plugin_id.as_str());
    remove_path_safely(&path)
}

/// 按已扫描的残留条目一键清理工作区数据（存储、授权、配置、插件备份与残留主题备份）。
pub fn cleanup_all_residuals(
    workspace_root: &Path,
    entries: &[ResidualEntryView],
    theme_backups: &[ThemeBackupResidualView],
) -> anyhow::Result<ResidualCleanupOutcome> {
    let mut freed_bytes: u64 = 0;
    let mut plugin_count: usize = 0;
    for entry in entries {
        let mut touched = false;
        if entry.has_storage {
            freed_bytes =
                freed_bytes.saturating_add(clear_storage(workspace_root, &entry.plugin_id)?);
            touched = true;
        }
        if entry.has_auth {
            freed_bytes = freed_bytes.saturating_add(clear_auth(workspace_root, &entry.plugin_id)?);
            touched = true;
        }
        if entry.has_config {
            freed_bytes =
                freed_bytes.saturating_add(clear_config(workspace_root, &entry.plugin_id)?);
            touched = true;
        }
        if entry.has_backups {
            freed_bytes =
                freed_bytes.saturating_add(clear_backups(workspace_root, &entry.plugin_id)?);
            touched = true;
        }
        if touched {
            plugin_count += 1;
        }
    }
    let mut theme_backup_count: usize = 0;
    for item in theme_backups {
        let path = workspace_root
            .join(COGX_DIR_NAME)
            .join("backups")
            .join("themes")
            .join(&item.theme_id);
        let existed = fs::symlink_metadata(&path).is_ok();
        let bytes = remove_path_safely(&path)?;
        freed_bytes = freed_bytes.saturating_add(bytes);
        if existed {
            theme_backup_count += 1;
        }
    }
    Ok(ResidualCleanupOutcome {
        freed_bytes,
        plugin_count,
        theme_backup_count,
    })
}

// 扫描已删除主题的备份：对应主题目录已不存在时，其备份目录视为残留。
fn scan_theme_backups(cogx_dir: &Path) -> anyhow::Result<Vec<ThemeBackupResidualView>> {
    let backups_root = cogx_dir.join("backups").join("themes");
    let themes_root = cogx_dir.join("themes");
    let entries = match fs::read_dir(&backups_root) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to list {}: {error}",
                backups_root.display()
            ))
            .into());
        }
    };
    let mut items: Vec<(String, PathBuf)> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let file_type = match entry.file_type() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !file_type.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(|value| value.to_string()) else {
            continue;
        };
        let Ok((source, theme_name)) = parse_theme_id(&name) else {
            continue;
        };
        if !source.is_local() {
            continue;
        }
        if is_real_directory(&themes_root.join(theme_name.as_str())) {
            continue;
        }
        items.push((name, entry.path()));
    }
    items.sort_by(|left, right| left.0.cmp(&right.0));
    let mut result: Vec<ThemeBackupResidualView> = Vec::new();
    for (theme_id, path) in items {
        let records = crate::plugin::backup::list_backups(&path);
        if records.is_empty() {
            continue;
        }
        let mut size_bytes: u64 = 0;
        for record in &records {
            size_bytes = size_bytes.saturating_add(record.size_bytes);
        }
        result.push(ThemeBackupResidualView {
            theme_id,
            backup_count: records.len() as u64,
            size_bytes,
        });
    }
    Ok(result)
}

// 判断路径是否为真实目录（不跟随符号链接）。
fn is_real_directory(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(metadata) => metadata.is_dir(),
        Err(_) => false,
    }
}

// 列出目录下的合法插件子目录：跳过隐藏项、符号链接与非法插件标识。
fn list_plugin_dirs(directory: &Path) -> anyhow::Result<Vec<(PluginId, PathBuf)>> {
    let entries = match fs::read_dir(directory) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to list {}: {error}",
                directory.display()
            ))
            .into());
        }
    };
    let mut result: Vec<(PluginId, PathBuf)> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let file_type = match entry.file_type() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !file_type.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(|value| value.to_string()) else {
            continue;
        };
        let Ok(plugin_id) = PluginId::parse(&name) else {
            continue;
        };
        result.push((plugin_id, entry.path()));
    }
    result.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(result)
}

// 扫描目录下 `<plugin_id>.json` 普通文件，把插件标识与文件大小交给回调。
fn collect_plugin_files<F>(directory: &Path, mut on_file: F) -> anyhow::Result<()>
where
    F: FnMut(&PluginId, u64),
{
    let entries = match fs::read_dir(directory) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to list {}: {error}",
                directory.display()
            ))
            .into());
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let file_type = match entry.file_type() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !file_type.is_file() {
            continue;
        }
        let Some(file_name) = entry.file_name().to_str().map(|value| value.to_string()) else {
            continue;
        };
        let Some(stem) = file_name.strip_suffix(".json") else {
            continue;
        };
        let Ok(plugin_id) = PluginId::parse(stem) else {
            continue;
        };
        let size = match entry.metadata() {
            Ok(metadata) => metadata.len(),
            Err(_) => 0,
        };
        on_file(&plugin_id, size);
    }
    Ok(())
}

// 拼出 `.cogx/<dir>/<plugin_id>` 目录路径。
fn plugin_dir_path(workspace_root: &Path, dir: &str, plugin_id: &PluginId) -> PathBuf {
    workspace_root
        .join(COGX_DIR_NAME)
        .join(dir)
        .join(plugin_id.as_str())
}

// 拼出 `.cogx/<dir>/<plugin_id>.json` 文件路径。
fn plugin_file_path(workspace_root: &Path, dir: &str, plugin_id: &PluginId) -> PathBuf {
    workspace_root
        .join(COGX_DIR_NAME)
        .join(dir)
        .join(format!("{}.json", plugin_id.as_str()))
}

// 安全删除文件/目录/符号链接本身：不跟随链接，路径不存在返回 0。
fn remove_path_safely(path: &Path) -> anyhow::Result<u64> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to inspect residual path {}: {error}",
                path.display()
            ))
            .into());
        }
    };
    if metadata.file_type().is_symlink() {
        fs::remove_file(path).map_err(|error| {
            CogxError::internal(format!("failed to remove residual symlink: {error}"))
        })?;
        return Ok(0);
    }
    if metadata.is_dir() {
        let (bytes, _) = directory_stats(path)?;
        fs::remove_dir_all(path).map_err(|error| {
            CogxError::internal(format!("failed to remove residual directory: {error}"))
        })?;
        return Ok(bytes);
    }
    let size = metadata.len();
    fs::remove_file(path)
        .map_err(|error| CogxError::internal(format!("failed to remove residual file: {error}")))?;
    Ok(size)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
