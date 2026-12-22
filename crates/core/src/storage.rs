//! 插件数据存储：`.cogx/storage/<plugin_id>/` 下的文件读写、目录列表、硬删除与配额计数。
//!
//! 路径规则复用文件底座；usage 在内存中增量维护，启动时扫描一次，写盘成功才更新。

use cogx_fs as fs;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::contract::PluginId;
use crate::error::CogxError;
use crate::file::directory_stats;

mod list;
mod ops;

pub(crate) use list::list_entries;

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
    /// 是否为目录。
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
    /// 以默认配额与目录列表上限创建插件存储服务。
    pub fn new(root: PathBuf) -> Self {
        Self::with_limits(root, DEFAULT_STORAGE_QUOTA_BYTES, MAX_STORAGE_LIST_ENTRIES)
    }

    /// 以指定配额与目录列表上限创建插件存储服务。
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
        let mut quotas = self
            .quotas
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        quotas.insert(plugin_id.clone(), quota_bytes);
    }

    // 取单个插件当前生效的配额：优先使用授权表同步来的独立配额，否则用默认配额。
    fn quota_for(&self, plugin_id: &PluginId) -> u64 {
        let quotas = self
            .quotas
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
        let operation = self
            .operation_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let used = self.scan_plugin_usage(plugin_id)?;
        {
            let mut usage = self
                .usage
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            usage.insert(plugin_id.clone(), used);
        }
        drop(operation);
        Ok(used)
    }

    fn scan_plugin_usage(&self, plugin_id: &PluginId) -> anyhow::Result<u64> {
        Ok(directory_stats(&self.plugin_root(plugin_id))?.0)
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
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
