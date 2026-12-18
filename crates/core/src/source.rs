//! 挂载源登记与扫描：全局 `sources/<来源>.json` 一源一文件，本地目录 0–1 级原路径扫描。
//!
//! 挂载源标识为 `mount-<32hex>`，由规范化后的本地目录路径做 128 位 FNV-1a 哈希得到；
//! 不合规目录名直接忽略，任何操作都不写入用户的挂载目录。

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::Deserialize;
use serde::Serialize;

use crate::contract::MountPluginView;
use crate::contract::MountSourceView;
use crate::contract::SourceId;
use crate::error::CogxError;
use crate::file::write_json_atomic;
use crate::plugin::scan_plugins;

/// 128 位 FNV-1a 偏移基。
const FNV_OFFSET_128: u128 = 0x6c62272e07bb014262b821756295c58d;
/// 128 位 FNV-1a 质数。
const FNV_PRIME_128: u128 = 0x0000000001000000000000000000013b;

/// 挂载源落盘文件内容：文件名即来源标识，内部不重复存。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct MountSourceFile {
    /// 规范化的本地目录绝对路径。
    path: String,
    /// 登记时间（Unix 毫秒）。
    created_at: i64,
    /// 最近一次扫描更新时间（Unix 毫秒）。
    updated_at: i64,
    /// 最近一次扫描到的插件摘要。
    #[serde(default)]
    plugins: Vec<MountPluginView>,
}

struct MountSourceState {
    sources: HashMap<SourceId, MountSourceFile>,
}

/// 挂载源登记表：内存镜像 + `~/.cogx_global/sources/` 落盘。
pub struct MountSourceRegistry {
    /// `sources/` 目录路径。
    root: PathBuf,
    /// 来源标识到登记记录的内存映射。
    state: Mutex<MountSourceState>,
    /// 加载阶段发现的损坏记录警告。
    load_warning: Option<String>,
}

impl MountSourceRegistry {
    /// 从 `sources/` 目录加载全部挂载源；损坏文件跳过并记录警告。
    pub fn load(root: PathBuf) -> Self {
        let mut sources: HashMap<SourceId, MountSourceFile> = HashMap::new();
        let mut warnings: Vec<String> = Vec::new();
        match fs::read_dir(&root) {
            Ok(entries) => {
                let mut paths: Vec<PathBuf> = Vec::new();
                for entry in entries {
                    let entry = match entry {
                        Ok(value) => value,
                        Err(error) => {
                            warnings.push(format!("failed to read source entry: {error}"));
                            continue;
                        }
                    };
                    let file_type = match entry.file_type() {
                        Ok(value) => value,
                        Err(_) => continue,
                    };
                    if file_type.is_file() {
                        paths.push(entry.path());
                    }
                }
                paths.sort();
                for path in paths {
                    let Some(file_name) = path.file_name().and_then(|value| value.to_str()) else {
                        continue;
                    };
                    let Some(stem) = file_name.strip_suffix(".json") else {
                        continue;
                    };
                    let Ok(source_id) = SourceId::parse(stem) else {
                        continue;
                    };
                    if !source_id.is_mount() {
                        continue;
                    }
                    let raw = match fs::read_to_string(&path) {
                        Ok(value) => value,
                        Err(error) => {
                            warnings.push(format!(
                                "failed to read source record {}: {error}",
                                path.display()
                            ));
                            continue;
                        }
                    };
                    match serde_json::from_str::<MountSourceFile>(&raw) {
                        Ok(record) => {
                            sources.insert(source_id, record);
                        }
                        Err(error) => {
                            warnings.push(format!(
                                "source record is corrupted {}: {error}",
                                path.display()
                            ));
                        }
                    }
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => warnings.push(format!(
                "failed to read source directory {}: {error}",
                root.display()
            )),
        }
        let load_warning = if warnings.is_empty() {
            None
        } else {
            Some(warnings.join("; "))
        };
        Self {
            root,
            state: Mutex::new(MountSourceState { sources }),
            load_warning,
        }
    }

    /// 加载阶段产生的警告文本。
    pub fn load_warning(&self) -> Option<&str> {
        self.load_warning.as_deref()
    }

    /// 登记本地目录为挂载源：扫描目录并原子写盘，重复登记同一路径会刷新扫描结果。
    pub fn register(&self, directory: &Path, now_ms: i64) -> anyhow::Result<MountSourceView> {
        let canonical = validate_mount_directory(directory)?;
        let path_text = path_to_text(&canonical)?;
        let source_id = mount_source_id_for_path_text(&path_text)?;
        let plugins = scan_mount_plugins(&canonical)?;
        let mut state = match self.state.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        let created_at = match state.sources.get(&source_id) {
            Some(existing) => {
                if existing.path != path_text {
                    return Err(CogxError::internal(format!(
                        "mount source hash collision: {source_id}"
                    ))
                    .into());
                }
                existing.created_at
            }
            None => now_ms,
        };
        let file = MountSourceFile {
            path: path_text.clone(),
            created_at,
            updated_at: now_ms,
            plugins: plugins.clone(),
        };
        self.persist(&source_id, &file)?;
        state.sources.insert(source_id.clone(), file);
        Ok(MountSourceView {
            source_id,
            path: path_text,
            available: true,
            plugins,
            created_at,
            updated_at: now_ms,
        })
    }

    /// 重新扫描已登记的挂载源；目录不可用时返回 NOT_FOUND。
    pub fn rescan(&self, source_id: &SourceId, now_ms: i64) -> anyhow::Result<MountSourceView> {
        require_mount_source(source_id)?;
        let mut state = match self.state.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        let Some(existing) = state.sources.get(source_id).cloned() else {
            return Err(
                CogxError::not_found(format!("mount source not found: {source_id}")).into(),
            );
        };
        let directory = PathBuf::from(&existing.path);
        let metadata = fs::metadata(&directory).map_err(|error| {
            CogxError::not_found(format!(
                "mount source directory is unavailable: {} ({error})",
                existing.path
            ))
        })?;
        if !metadata.is_dir() {
            return Err(CogxError::not_found(format!(
                "mount source path is not a directory: {}",
                existing.path
            ))
            .into());
        }
        let canonical = fs::canonicalize(&directory).map_err(|error| {
            CogxError::not_found(format!(
                "mount source directory is unavailable: {} ({error})",
                existing.path
            ))
        })?;
        let plugins = scan_mount_plugins(&canonical)?;
        let file = MountSourceFile {
            path: existing.path.clone(),
            created_at: existing.created_at,
            updated_at: now_ms,
            plugins: plugins.clone(),
        };
        self.persist(source_id, &file)?;
        state.sources.insert(source_id.clone(), file);
        Ok(MountSourceView {
            source_id: source_id.clone(),
            path: existing.path,
            available: true,
            plugins,
            created_at: existing.created_at,
            updated_at: now_ms,
        })
    }

    /// 移除挂载源登记：只删全局登记文件，不触碰挂载目录与工作区数据。
    pub fn remove(&self, source_id: &SourceId) -> anyhow::Result<bool> {
        require_mount_source(source_id)?;
        let mut state = match self.state.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        let path = self.file_path(source_id);
        let file_removed = match fs::remove_file(&path) {
            Ok(()) => true,
            Err(error) if error.kind() == ErrorKind::NotFound => false,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to remove source record: {error}"
                ))
                .into());
            }
        };
        let memory_removed = state.sources.remove(source_id).is_some();
        Ok(file_removed || memory_removed)
    }

    /// 列出全部挂载源：目录可用时实时扫描插件列表，不可用时保留上次结果。
    pub fn list(&self) -> Vec<MountSourceView> {
        let records: Vec<(SourceId, MountSourceFile)> = {
            let state = match self.state.lock() {
                Ok(value) => value,
                Err(poisoned) => poisoned.into_inner(),
            };
            let mut items: Vec<(SourceId, MountSourceFile)> = Vec::new();
            for (source_id, file) in &state.sources {
                items.push((source_id.clone(), file.clone()));
            }
            items
        };
        let mut views: Vec<MountSourceView> = Vec::new();
        for (source_id, file) in records {
            let directory = PathBuf::from(&file.path);
            let available = directory.is_dir();
            let plugins = if available {
                match scan_mount_plugins(&directory) {
                    Ok(value) => value,
                    Err(_) => file.plugins.clone(),
                }
            } else {
                file.plugins.clone()
            };
            views.push(MountSourceView {
                source_id,
                path: file.path,
                available,
                plugins,
                created_at: file.created_at,
                updated_at: file.updated_at,
            });
        }
        views.sort_by(|left, right| left.source_id.cmp(&right.source_id));
        views
    }

    /// 返回全部登记挂载源及其目录，供工作区运行时原路径扫描。
    pub fn scan_entries(&self) -> Vec<(SourceId, PathBuf)> {
        let state = match self.state.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut entries: Vec<(SourceId, PathBuf)> = Vec::new();
        for (source_id, file) in &state.sources {
            entries.push((source_id.clone(), PathBuf::from(&file.path)));
        }
        entries.sort_by(|left, right| left.0.cmp(&right.0));
        entries
    }

    // 落盘到 `sources/<source_id>.json`。
    fn persist(&self, source_id: &SourceId, file: &MountSourceFile) -> anyhow::Result<()> {
        if let Err(error) = fs::create_dir_all(&self.root) {
            return Err(
                CogxError::internal(format!("failed to create source directory: {error}")).into(),
            );
        }
        write_json_atomic(&self.file_path(source_id), file)
    }

    // 登记文件路径。
    fn file_path(&self, source_id: &SourceId) -> PathBuf {
        self.root.join(format!("{}.json", source_id.as_str()))
    }
}

/// 由本地目录计算挂载源标识：规范化路径取 128 位 FNV-1a 哈希。
pub fn mount_source_id_for(directory: &Path) -> anyhow::Result<SourceId> {
    let canonical = validate_mount_directory(directory)?;
    let path_text = path_to_text(&canonical)?;
    mount_source_id_for_path_text(&path_text)
}

// 校验挂载目录存在且为真实目录（不接受符号链接根）。
fn validate_mount_directory(directory: &Path) -> anyhow::Result<PathBuf> {
    if directory.as_os_str().is_empty() {
        return Err(CogxError::invalid_argument("mount directory must not be empty").into());
    }
    let metadata = fs::metadata(directory).map_err(|error| {
        CogxError::not_found(format!(
            "mount directory is unavailable: {} ({error})",
            directory.display()
        ))
    })?;
    if !metadata.is_dir() {
        return Err(CogxError::invalid_argument(format!(
            "mount path is not a directory: {}",
            directory.display()
        ))
        .into());
    }
    let canonical = fs::canonicalize(directory).map_err(|error| {
        CogxError::not_found(format!(
            "mount directory is unavailable: {} ({error})",
            directory.display()
        ))
    })?;
    let link_metadata = fs::symlink_metadata(&canonical).map_err(|error| {
        CogxError::not_found(format!(
            "mount directory is unavailable: {} ({error})",
            canonical.display()
        ))
    })?;
    if link_metadata.file_type().is_symlink() || !link_metadata.is_dir() {
        return Err(CogxError::invalid_argument("mount directory must be a real directory").into());
    }
    Ok(canonical)
}

// 由规范化路径文本计算来源标识；对路径做去尾斜杠、分隔符与平台大小写归一化。
fn mount_source_id_for_path_text(path_text: &str) -> anyhow::Result<SourceId> {
    let normalized = normalize_path_for_hash(path_text);
    let hash = fnv1a_128(normalized.as_bytes());
    SourceId::parse(&format!("mount-{hash:032x}"))
}

// 路径哈希输入归一化：统一分隔符、去尾斜杠，macOS/Windows 按大小写不敏感归一。
fn normalize_path_for_hash(path_text: &str) -> String {
    let mut unified = path_text.replace('\\', "/");
    while unified.len() > 1 && unified.ends_with('/') {
        unified.pop();
    }
    if cfg!(any(target_os = "windows", target_os = "macos")) {
        return unified.to_lowercase();
    }
    unified
}

// 128 位 FNV-1a 哈希，跨平台确定且无需外部依赖。
fn fnv1a_128(bytes: &[u8]) -> u128 {
    let mut hash = FNV_OFFSET_128;
    for byte in bytes {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME_128);
    }
    hash
}

// 把规范路径转成落盘字符串；Windows 盘符路径剥离 `\\?\` 扩展前缀。
fn path_to_text(path: &Path) -> anyhow::Result<String> {
    let text = match path.to_str() {
        Some(value) => value,
        None => {
            return Err(CogxError::invalid_argument("mount path must be valid UTF-8").into());
        }
    };
    #[cfg(windows)]
    {
        if let Some(stripped) = text.strip_prefix(r"\\?\")
            && stripped.as_bytes().get(1) == Some(&b':')
        {
            return Ok(stripped.to_string());
        }
    }
    Ok(text.to_string())
}

// 校验来源标识必须是挂载源。
fn require_mount_source(source_id: &SourceId) -> anyhow::Result<()> {
    if !source_id.is_mount() {
        return Err(CogxError::invalid_argument(format!(
            "source is not a mount source: {source_id}"
        ))
        .into());
    }
    Ok(())
}

// 扫描挂载目录（0–1 级），只读取元数据并转为视图摘要；不合规目录由扫描器忽略。
fn scan_mount_plugins(directory: &Path) -> anyhow::Result<Vec<MountPluginView>> {
    let scanned = scan_plugins(directory)?;
    let mut plugins: Vec<MountPluginView> = Vec::new();
    for plugin in scanned {
        plugins.push(MountPluginView {
            plugin_name: plugin.plugin_name,
            title: plugin.meta.title,
            version: plugin.meta.version,
            description: plugin.meta.description,
        });
    }
    plugins.sort_by(|left, right| left.plugin_name.cmp(&right.plugin_name));
    Ok(plugins)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
