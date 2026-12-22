use cogx_fs as fs;
use std::io::ErrorKind;
use std::time::UNIX_EPOCH;

use crate::contract::PluginId;
use crate::error::CogxError;
use crate::file::directory_stats;
use crate::file::is_hidden_name;
use crate::file::resolve_within_root;
use crate::file::validate_relative_path;
use crate::file::write_atomic;

use super::MAX_STORAGE_FILE_BYTES;
use super::StorageEntry;
use super::StorageService;
use super::StorageUsage;

impl StorageService {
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
        let operation = self
            .operation_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
            let mut usage = self
                .usage
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let used = self.ensure_usage_loaded(&mut usage, plugin_id)?;
            let after = used.saturating_sub(old_size).saturating_add(new_size);
            if after > quota {
                return Err(CogxError::too_large("storage quota exceeded").into());
            }
            after
        };
        write_atomic(&resolved, bytes)?;
        {
            let mut usage = self
                .usage
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        let operation = self
            .operation_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
            let total = directory_stats(&literal)?.0;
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
            let mut usage = self
                .usage
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        let operation = self
            .operation_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let root = self.plugin_root(plugin_id);
        let metadata = match fs::symlink_metadata(&root) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let mut usage = self
                    .usage
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        let removed_bytes = directory_stats(&root)?.0;
        fs::remove_dir_all(&root).map_err(|error| {
            CogxError::internal(format!("failed to clear plugin storage: {error}"))
        })?;
        {
            let mut usage = self
                .usage
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            usage.insert(plugin_id.clone(), 0);
        }
        drop(operation);
        Ok(removed_bytes)
    }

    /// 读取内存中的占用与配额；首次访问会扫描一次该插件目录。
    pub fn usage(&self, plugin_id: &PluginId) -> anyhow::Result<StorageUsage> {
        let cached = {
            let usage = self
                .usage
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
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
