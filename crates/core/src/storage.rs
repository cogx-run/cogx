//! 插件数据存储：`.cogx/storage/<plugin_id>/` 下的文件读写、目录列表、硬删除与配额计数。
//!
//! 路径规则复用文件底座；usage 在内存中增量维护，启动时扫描一次，写盘成功才更新。

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use crate::contract::PluginId;
use crate::error::CogxError;
use crate::file::is_hidden_name;
use crate::file::resolve_within_root;
use crate::file::validate_relative_path;
use crate::file::write_atomic;

/// 单文件上限 32 MB。
pub const MAX_STORAGE_FILE_BYTES: u64 = 32 * 1024 * 1024;
/// 默认每插件总配额 1024 MB。
pub const DEFAULT_STORAGE_QUOTA_BYTES: u64 = 1024 * 1024 * 1024;
/// 单次列表最多返回 5000 条。
pub const MAX_STORAGE_LIST_ENTRIES: usize = 5000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageUsage {
    pub used: u64,
    pub quota: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageEntry {
    pub path: String,
    pub is_directory: bool,
    pub size: Option<u64>,
    pub modified: Option<i64>,
}

/// 存储服务：同步文件读写 + 内存配额计数。
///
/// 写/删操作串行化，保证配额判定与目录实际占用一致；读与列目录不加写锁。
#[derive(Debug)]
pub struct StorageService {
    root: PathBuf,
    quota_bytes: u64,
    max_list_entries: usize,
    usage: Mutex<HashMap<PluginId, u64>>,
    operation_lock: Mutex<()>,
}

impl StorageService {
    pub fn new(root: PathBuf) -> Self {
        Self::with_limits(root, DEFAULT_STORAGE_QUOTA_BYTES, MAX_STORAGE_LIST_ENTRIES)
    }

    pub fn with_limits(root: PathBuf, quota_bytes: u64, max_list_entries: usize) -> Self {
        Self {
            root,
            quota_bytes,
            max_list_entries,
            usage: Mutex::new(HashMap::new()),
            operation_lock: Mutex::new(()),
        }
    }

    fn plugin_root(&self, plugin_id: &PluginId) -> PathBuf {
        self.root.join(plugin_id.as_str())
    }

    /// 启动时按插件扫描一次目录，写入内存占用计数。
    pub fn initialize_usage(&self, plugin_id: &PluginId) -> anyhow::Result<u64> {
        let operation = match self.operation_lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let used = self.scan_plugin_usage(plugin_id)?;
        {
            let mut usage = match self.usage.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            usage.insert(plugin_id.clone(), used);
        }
        drop(operation);
        Ok(used)
    }

    fn scan_plugin_usage(&self, plugin_id: &PluginId) -> anyhow::Result<u64> {
        directory_file_bytes(&self.plugin_root(plugin_id))
    }

    fn ensure_usage_loaded(
        &self,
        usage: &mut HashMap<PluginId, u64>,
        plugin_id: &PluginId,
    ) -> anyhow::Result<u64> {
        if let Some(value) = usage.get(plugin_id) {
            return Ok(*value);
        }
        let used = self.scan_plugin_usage(plugin_id)?;
        usage.insert(plugin_id.clone(), used);
        Ok(used)
    }

    fn ensure_plugin_root(&self, plugin_id: &PluginId) -> anyhow::Result<PathBuf> {
        let root = self.plugin_root(plugin_id);
        match fs::symlink_metadata(&root) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(CogxError::invalid_argument(
                        "plugin storage root must not be a symlink",
                    )
                    .into());
                }
                if !metadata.is_dir() {
                    return Err(CogxError::invalid_argument(
                        "plugin storage root is not a directory",
                    )
                    .into());
                }
                Ok(root)
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                fs::create_dir_all(&root).map_err(|error| {
                    CogxError::internal(format!("failed to create plugin storage root: {error}"))
                })?;
                Ok(root)
            }
            Err(error) => Err(CogxError::internal(format!(
                "failed to inspect plugin storage root: {error}"
            ))
            .into()),
        }
    }

    /// 读取文件原始字节；文件不存在返回 `NOT_FOUND`，目标是目录返回 `INVALID_ARGUMENT`。
    pub fn read(&self, plugin_id: &PluginId, path: &str) -> anyhow::Result<Vec<u8>> {
        let validated = validate_relative_path(path)?;
        let root = self.plugin_root(plugin_id);
        match fs::symlink_metadata(&root) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() || !metadata.is_dir() {
                    return Err(
                        CogxError::invalid_argument("plugin storage root is invalid").into(),
                    );
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(CogxError::not_found("storage file not found").into());
            }
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect plugin storage root: {error}"
                ))
                .into());
            }
        }
        let resolved = resolve_within_root(&root, &validated)?;
        let metadata = match fs::metadata(&resolved) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(CogxError::not_found("storage file not found").into());
            }
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect storage file: {error}"
                ))
                .into());
            }
        };
        if !metadata.is_file() {
            return Err(CogxError::invalid_argument("storage path is not a file").into());
        }
        fs::read(&resolved).map_err(|error| {
            if error.kind() == ErrorKind::NotFound {
                CogxError::not_found("storage file not found").into()
            } else {
                CogxError::internal(format!("failed to read storage file: {error}")).into()
            }
        })
    }

    /// 写入原始字节：校验路径与配额、父目录自动创建、原子替换，成功后才更新内存计数。
    pub fn write(&self, plugin_id: &PluginId, path: &str, bytes: &[u8]) -> anyhow::Result<()> {
        let validated = validate_relative_path(path)?;
        let new_size = bytes.len() as u64;
        if new_size > MAX_STORAGE_FILE_BYTES {
            return Err(CogxError::too_large("storage file exceeds 32 MB").into());
        }
        let operation = match self.operation_lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let root = self.ensure_plugin_root(plugin_id)?;
        let resolved = resolve_within_root(&root, &validated)?;
        let old_size = match fs::metadata(&resolved) {
            Ok(metadata) => {
                if metadata.is_dir() {
                    return Err(CogxError::invalid_argument("storage path is a directory").into());
                }
                metadata.len()
            }
            Err(error) if error.kind() == ErrorKind::NotFound => 0,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect storage path: {error}"
                ))
                .into());
            }
        };
        let after_write = {
            let mut usage = match self.usage.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let used = self.ensure_usage_loaded(&mut usage, plugin_id)?;
            let after = used.saturating_sub(old_size).saturating_add(new_size);
            if after > self.quota_bytes {
                return Err(CogxError::too_large("存储配额已满").into());
            }
            after
        };
        write_atomic(&resolved, bytes)?;
        {
            let mut usage = match self.usage.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            usage.insert(plugin_id.clone(), after_write);
        }
        drop(operation);
        Ok(())
    }

    /// 单层列目录；条目按名称升序，超过上限截断并返回 `truncated = true`。
    pub fn list(
        &self,
        plugin_id: &PluginId,
        path: &str,
    ) -> anyhow::Result<(Vec<StorageEntry>, bool)> {
        let (base_path, root) = if path.is_empty() {
            (String::new(), self.plugin_root(plugin_id))
        } else {
            let validated = validate_relative_path(path)?;
            (validated, self.plugin_root(plugin_id))
        };
        let target = if base_path.is_empty() {
            match fs::symlink_metadata(&root) {
                Ok(metadata) => {
                    if metadata.file_type().is_symlink() || !metadata.is_dir() {
                        return Err(
                            CogxError::invalid_argument("plugin storage root is invalid").into(),
                        );
                    }
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    return Ok((Vec::new(), false));
                }
                Err(error) => {
                    return Err(CogxError::internal(format!(
                        "failed to inspect plugin storage root: {error}"
                    ))
                    .into());
                }
            }
            root
        } else {
            match fs::symlink_metadata(&root) {
                Ok(metadata) => {
                    if metadata.file_type().is_symlink() || !metadata.is_dir() {
                        return Err(
                            CogxError::invalid_argument("plugin storage root is invalid").into(),
                        );
                    }
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    return Ok((Vec::new(), false));
                }
                Err(error) => {
                    return Err(CogxError::internal(format!(
                        "failed to inspect plugin storage root: {error}"
                    ))
                    .into());
                }
            }
            let resolved = resolve_within_root(&root, &base_path)?;
            match fs::symlink_metadata(&resolved) {
                Ok(metadata) => {
                    if metadata.file_type().is_symlink() {
                        return Ok((Vec::new(), false));
                    }
                    if !metadata.is_dir() {
                        return Err(CogxError::invalid_argument(
                            "storage list target is not a directory",
                        )
                        .into());
                    }
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    return Ok((Vec::new(), false));
                }
                Err(error) => {
                    return Err(CogxError::internal(format!(
                        "failed to inspect list target: {error}"
                    ))
                    .into());
                }
            }
            resolved
        };
        let entries = match fs::read_dir(&target) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok((Vec::new(), false)),
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to list storage directory: {error}"
                ))
                .into());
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
            if is_hidden_name(&file_name) {
                continue;
            }
            let file_type = match entry.file_type() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if file_type.is_symlink() {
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
        let truncated = items.len() > self.max_list_entries;
        items.truncate(self.max_list_entries);
        Ok((items, truncated))
    }

    /// 硬删除文件或目录；删不存在的路径返回成功。
    pub fn delete(&self, plugin_id: &PluginId, path: &str) -> anyhow::Result<()> {
        let validated = validate_relative_path(path)?;
        let operation = match self.operation_lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let root = self.plugin_root(plugin_id);
        match fs::symlink_metadata(&root) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() || !metadata.is_dir() {
                    return Err(
                        CogxError::invalid_argument("plugin storage root is invalid").into(),
                    );
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect plugin storage root: {error}"
                ))
                .into());
            }
        }
        let resolved = resolve_within_root(&root, &validated)?;
        let metadata = match fs::symlink_metadata(&resolved) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect delete target: {error}"
                ))
                .into());
            }
        };
        let removed_bytes = if metadata.is_dir() {
            let total = directory_file_bytes(&resolved)?;
            fs::remove_dir_all(&resolved).map_err(|error| {
                CogxError::internal(format!("failed to delete storage directory: {error}"))
            })?;
            total
        } else {
            let size = if metadata.is_file() {
                metadata.len()
            } else {
                0
            };
            fs::remove_file(&resolved).map_err(|error| {
                CogxError::internal(format!("failed to delete storage file: {error}"))
            })?;
            size
        };
        {
            let mut usage = match self.usage.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let used = self.ensure_usage_loaded(&mut usage, plugin_id)?;
            usage.insert(plugin_id.clone(), used.saturating_sub(removed_bytes));
        }
        drop(operation);
        Ok(())
    }

    /// 读取内存中的占用与配额；首次访问会扫描一次该插件目录。
    pub fn usage(&self, plugin_id: &PluginId) -> anyhow::Result<StorageUsage> {
        let cached = {
            let usage = match self.usage.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            usage.get(plugin_id).copied()
        };
        let used = match cached {
            Some(value) => value,
            None => self.initialize_usage(plugin_id)?,
        };
        Ok(StorageUsage {
            used,
            quota: self.quota_bytes,
        })
    }
}

// 迭代统计目录下所有普通文件字节数；跳过符号链接，避免绕出根目录。
fn directory_file_bytes(root: &Path) -> anyhow::Result<u64> {
    let metadata = match fs::symlink_metadata(root) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
        Err(error) => {
            return Err(
                CogxError::internal(format!("failed to inspect storage path: {error}")).into(),
            );
        }
    };
    if metadata.file_type().is_symlink() {
        return Ok(0);
    }
    if metadata.is_file() {
        return Ok(metadata.len());
    }
    if !metadata.is_dir() {
        return Ok(0);
    }
    let mut total = 0u64;
    let mut pending: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let entries = match fs::read_dir(&directory) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to scan storage directory: {error}"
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
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                pending.push(entry.path());
            } else if file_type.is_file() {
                let metadata = match entry.metadata() {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                total = total.saturating_add(metadata.len());
            }
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests;
