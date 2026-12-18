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

/// 插件存储用量快照。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageUsage {
    /// 当前已占用字节数。
    pub used: u64,
    /// 总配额字节数。
    pub quota: u64,
}

/// 单层目录列表里的一项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageEntry {
    /// 相对插件存储根的路径。
    pub path: String,
    pub is_directory: bool,
    /// 文件字节数；目录为 None。
    pub size: Option<u64>,
    /// 最后修改时间（Unix 毫秒）；目录为 None。
    pub modified: Option<i64>,
}

/// 存储服务：同步文件读写 + 内存配额计数。
///
/// 写/删操作串行化，保证配额判定与目录实际占用一致；读与列目录不加写锁。
#[derive(Debug)]
pub struct StorageService {
    /// 所有插件存储根目录的公共父目录。
    root: PathBuf,
    /// 未单独设置时的默认单插件配额（字节）。
    default_quota_bytes: u64,
    /// 单次目录列表返回上限。
    max_list_entries: usize,
    /// 插件标识到内存占用字节数的映射。
    usage: Mutex<HashMap<PluginId, u64>>,
    /// 插件标识到独立配额的映射；缺省使用默认配额。
    quotas: Mutex<HashMap<PluginId, u64>>,
    /// 写/删串行锁，保证配额判定与实际目录占用一致。
    operation_lock: Mutex<()>,
}

impl StorageService {
    pub fn new(root: PathBuf) -> Self {
        Self::with_limits(root, DEFAULT_STORAGE_QUOTA_BYTES, MAX_STORAGE_LIST_ENTRIES)
    }

    pub fn with_limits(root: PathBuf, quota_bytes: u64, max_list_entries: usize) -> Self {
        Self {
            root,
            default_quota_bytes: quota_bytes,
            max_list_entries,
            usage: Mutex::new(HashMap::new()),
            quotas: Mutex::new(HashMap::new()),
            operation_lock: Mutex::new(()),
        }
    }

    /// 设置单个插件的总配额（字节）；低于默认值或高于默认值都按设置值生效。
    pub fn set_quota(&self, plugin_id: &PluginId, quota_bytes: u64) {
        let mut quotas = match self.quotas.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        quotas.insert(plugin_id.clone(), quota_bytes);
    }

    // 取单个插件当前生效的配额：优先使用授权表同步来的独立配额，否则用默认配额。
    fn quota_for(&self, plugin_id: &PluginId) -> u64 {
        let quotas = match self.quotas.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        quotas
            .get(plugin_id)
            .copied()
            .unwrap_or(self.default_quota_bytes)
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

    /// 检查插件存储根：返回 false 表示不存在，true 表示有效真实目录，软链或非目录返回错误。
    fn inspect_plugin_root(&self, plugin_id: &PluginId) -> Result<bool, CogxError> {
        let root = self.plugin_root(plugin_id);
        match fs::symlink_metadata(&root) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() || !metadata.is_dir() {
                    Err(CogxError::invalid_argument(
                        "plugin storage root is invalid",
                    ))
                } else {
                    Ok(true)
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err(CogxError::internal(format!(
                "failed to inspect plugin storage root: {error}"
            ))),
        }
    }

    /// 确保插件存储根存在：拒绝软链与非目录，缺失时创建真实目录。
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
        if !self.inspect_plugin_root(plugin_id)? {
            return Err(CogxError::not_found("storage file not found").into());
        }
        let root = self.plugin_root(plugin_id);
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
        let quota = self.quota_for(plugin_id);
        let after_write = {
            let mut usage = match self.usage.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let used = self.ensure_usage_loaded(&mut usage, plugin_id)?;
            let after = used.saturating_sub(old_size).saturating_add(new_size);
            if after > quota {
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
        let base_path = if path.is_empty() {
            String::new()
        } else {
            validate_relative_path(path)?
        };
        if !self.inspect_plugin_root(plugin_id)? {
            return Ok((Vec::new(), false));
        }
        let root = self.plugin_root(plugin_id);
        let target = if base_path.is_empty() {
            root
        } else {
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
        if !self.inspect_plugin_root(plugin_id)? {
            return Ok(());
        }
        let root = self.plugin_root(plugin_id);
        // 先解析真实路径做越界检查；删除不跟随最后一段软链，只移除链接本身。
        resolve_within_root(&root, &validated)?;
        let literal = root.join(&validated);
        let metadata = match fs::symlink_metadata(&literal) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect delete target: {error}"
                ))
                .into());
            }
        };
        let removed_bytes = if metadata.file_type().is_symlink() {
            fs::remove_file(&literal).map_err(|error| {
                CogxError::internal(format!("failed to delete storage symlink: {error}"))
            })?;
            0
        } else if metadata.is_dir() {
            let total = directory_file_bytes(&literal)?;
            fs::remove_dir_all(&literal).map_err(|error| {
                CogxError::internal(format!("failed to delete storage directory: {error}"))
            })?;
            total
        } else {
            let size = if metadata.is_file() {
                metadata.len()
            } else {
                0
            };
            fs::remove_file(&literal).map_err(|error| {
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

    /// 清空插件的整个存储目录并归零内存计数，返回释放的字节数。
    ///
    /// 存储根是符号链接或普通文件时拒绝，避免跟随链接误删目录外内容。
    pub fn reset(&self, plugin_id: &PluginId) -> anyhow::Result<u64> {
        let operation = match self.operation_lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let root = self.plugin_root(plugin_id);
        let metadata = match fs::symlink_metadata(&root) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let mut usage = match self.usage.lock() {
                    Ok(guard) => guard,
                    Err(poisoned) => poisoned.into_inner(),
                };
                usage.insert(plugin_id.clone(), 0);
                drop(operation);
                return Ok(0);
            }
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect plugin storage root: {error}"
                ))
                .into());
            }
        };
        if metadata.file_type().is_symlink() {
            return Err(
                CogxError::invalid_argument("plugin storage root must not be a symlink").into(),
            );
        }
        if !metadata.is_dir() {
            return Err(
                CogxError::invalid_argument("plugin storage root is not a directory").into(),
            );
        }
        let removed_bytes = directory_file_bytes(&root)?;
        fs::remove_dir_all(&root).map_err(|error| {
            CogxError::internal(format!("failed to clear plugin storage: {error}"))
        })?;
        {
            let mut usage = match self.usage.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            usage.insert(plugin_id.clone(), 0);
        }
        drop(operation);
        Ok(removed_bytes)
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
            quota: self.quota_for(plugin_id),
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
