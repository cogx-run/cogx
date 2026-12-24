//! 插件备份目录规则：源码快照、索引读取、回退与过期清理。
//!
//! 目录结构为 `backups/<插件标识>/<时间戳>_<版本>/`，同级 `index.json` 记录每条快照的
//! 时间、版本与体积；索引缺失或损坏时按目录名兜底扫描，保证旧快照仍可列出与清理。

use cogx_fs as fs;
use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use serde_json::Value;
use serde_json::json;

use crate::contract::BackupCleanupResult;
use crate::error::CogxError;
use crate::file::copy_directory_tree;
use crate::file::directory_stats;
use crate::file::write_json_atomic;

/// 索引文件名。
const INDEX_FILE: &str = "index.json";
/// 一天的毫秒数，用于按天数判断过期备份。
const DAY_MS: i64 = 86_400_000;

/// 单条备份快照记录：来自 `index.json` 或目录兜底扫描。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupRecord {
    /// 备份目录名（`<时间戳>_<版本>`）。
    pub name: String,
    /// 快照时间（Unix 毫秒）。
    pub timestamp_ms: i64,
    /// 快照时的插件版本。
    pub version: String,
    /// 快照占用字节数。
    pub size_bytes: u64,
}

/// 一次源码快照的结果：备份目录名、时间戳、版本与占用字节数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupSnapshot {
    /// 备份目录名。
    pub name: String,
    /// 快照时间（Unix 毫秒）。
    pub timestamp_ms: i64,
    /// 快照时的插件版本。
    pub version: String,
    /// 快照占用字节数。
    pub size_bytes: u64,
}

/// 生成不冲突的备份目录路径：`<now_ms>_<版本>`，冲突时追加 `-1`、`-2` 等后缀。
///
/// 只计算路径并检查是否已存在，不创建目录；目录创建与源码复制由调用方负责。
pub fn allocate_backup_directory(root: &Path, now_ms: i64, version: &str) -> PathBuf {
    let base = format!("{now_ms}_{version}");
    let mut candidate = root.join(&base);
    let mut suffix = 1u32;
    while candidate.exists() {
        candidate = root.join(format!("{base}-{suffix}"));
        suffix = suffix.saturating_add(1);
    }
    candidate
}

/// 校验备份目录名：只允许单层目录名，拒绝空串、点目录与路径分隔符。
pub fn validate_backup_name(name: &str) -> anyhow::Result<()> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains('/')
        || name.contains('\\')
        || name.contains('\0')
    {
        return Err(CogxError::invalid_argument(format!("invalid backup name: {name}")).into());
    }
    Ok(())
}

/// 向 `backups/<插件标识>/index.json` 追加一条快照记录；旧索引损坏时按空列表重写。
pub fn append_backup_index(
    root: &Path,
    name: &str,
    timestamp_ms: i64,
    version: &str,
    size_bytes: u64,
) -> anyhow::Result<()> {
    let mut items = read_index_values(root);
    items.push(record_to_json(name, timestamp_ms, version, size_bytes));
    write_index_values(root, &items)
}

/// 把源码目录（插件或主题）快照进备份根目录并写入索引；复制或索引失败时清理半成品。
pub fn snapshot_source(
    root: &Path,
    source_dir: &Path,
    now_ms: i64,
    version: &str,
) -> anyhow::Result<BackupSnapshot> {
    fs::create_dir_all(root).map_err(|error| {
        CogxError::internal(format!("failed to create backup directory: {error}"))
    })?;
    let backup_dir = allocate_backup_directory(root, now_ms, version);
    if let Err(error) = copy_directory_tree(source_dir, &backup_dir) {
        let _ = fs::remove_dir_all(&backup_dir);
        return Err(error);
    }
    let (size_bytes, _) = match directory_stats(&backup_dir) {
        Ok(value) => value,
        Err(error) => {
            let _ = fs::remove_dir_all(&backup_dir);
            return Err(error);
        }
    };
    let name = match backup_dir.file_name().and_then(|value| value.to_str()) {
        Some(value) => value.to_string(),
        None => {
            let _ = fs::remove_dir_all(&backup_dir);
            return Err(CogxError::internal("backup directory name is not valid UTF-8").into());
        }
    };
    if let Err(error) = append_backup_index(root, &name, now_ms, version, size_bytes) {
        let _ = fs::remove_dir_all(&backup_dir);
        return Err(error);
    }
    Ok(BackupSnapshot {
        name,
        timestamp_ms: now_ms,
        version: version.to_string(),
        size_bytes,
    })
}

/// 列出备份根目录下的全部快照：优先读索引，缺失或损坏时扫描目录兜底，按时间倒序返回。
pub fn list_backups(root: &Path) -> Vec<BackupRecord> {
    let mut records: Vec<BackupRecord> = Vec::new();
    let mut indexed: HashSet<String> = HashSet::new();
    for value in read_index_values(root) {
        let Some(record) = backup_record_from_json(&value) else {
            continue;
        };
        if !is_real_directory(&root.join(&record.name)) {
            continue;
        }
        indexed.insert(record.name.clone());
        records.push(record);
    }
    let entries = match fs::read_dir(root) {
        Ok(value) => value,
        Err(_) => return sort_backups(records),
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
        if !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if indexed.contains(&name) {
            continue;
        }
        let Some((timestamp_ms, version)) = parse_backup_directory_name(&name) else {
            continue;
        };
        let size_bytes = match directory_stats(&entry.path()) {
            Ok((bytes, _)) => bytes,
            Err(_) => 0,
        };
        records.push(BackupRecord {
            name,
            timestamp_ms,
            version,
            size_bytes,
        });
    }
    sort_backups(records)
}

/// 把指定备份还原到目标源码目录：先复制到临时目录，再替换目标目录，失败保留原目录。
pub fn restore_backup_source(root: &Path, name: &str, target_dir: &Path) -> anyhow::Result<()> {
    validate_backup_name(name)?;
    let source = root.join(name);
    if !is_real_directory(&source) {
        return Err(CogxError::not_found(format!("backup not found: {name}")).into());
    }
    let parent = match target_dir.parent() {
        Some(value) => value,
        None => {
            return Err(
                CogxError::invalid_argument("restore target has no parent directory").into(),
            );
        }
    };
    fs::create_dir_all(parent).map_err(|error| {
        CogxError::internal(format!(
            "failed to create restore target parent directory: {error}"
        ))
    })?;
    let staged = allocate_temp_directory(parent, ".cogx-restore-new");
    if let Err(error) = copy_directory_tree(&source, &staged) {
        let _ = fs::remove_dir_all(&staged);
        return Err(error);
    }
    let had_target = target_dir.exists();
    let mut old_dir: Option<PathBuf> = None;
    if had_target {
        let previous = allocate_temp_directory(parent, ".cogx-restore-old");
        if let Err(error) = fs::rename(target_dir, &previous) {
            let _ = fs::remove_dir_all(&staged);
            return Err(CogxError::internal(format!(
                "failed to move current target directory aside: {error}"
            ))
            .into());
        }
        old_dir = Some(previous);
    }
    if let Err(error) = fs::rename(&staged, target_dir) {
        let _ = fs::remove_dir_all(&staged);
        if let Some(previous) = &old_dir
            && let Err(rollback_error) = fs::rename(previous, target_dir)
        {
            return Err(CogxError::internal(format!(
                "failed to replace target directory with backup: {error}; rollback failed: {rollback_error}"
            ))
            .into());
        }
        return Err(CogxError::internal(format!(
            "failed to replace target directory with backup: {error}"
        ))
        .into());
    }
    if let Some(previous) = old_dir {
        let _ = fs::remove_dir_all(previous);
    }
    Ok(())
}

/// 清理旧备份：可按保留条数或天数删除，返回删除数量与释放字节，并重写索引。
pub fn cleanup_backups(
    root: &Path,
    keep_count: Option<u32>,
    older_than_days: Option<u32>,
    now_ms: i64,
) -> anyhow::Result<BackupCleanupResult> {
    if keep_count.is_none() && older_than_days.is_none() {
        return Err(CogxError::invalid_argument(
            "backup cleanup requires keep_count or older_than_days",
        )
        .into());
    }
    if keep_count == Some(0) {
        return Err(CogxError::invalid_argument("keep_count must be greater than 0").into());
    }
    if older_than_days == Some(0) {
        return Err(CogxError::invalid_argument("older_than_days must be greater than 0").into());
    }
    if !is_real_directory(root) {
        return Ok(BackupCleanupResult {
            deleted_backups: 0,
            freed_bytes: 0,
        });
    }
    let records = list_backups(root);
    let mut kept: Vec<Value> = Vec::new();
    let mut deleted_backups: u64 = 0;
    let mut freed_bytes: u64 = 0;
    for (index, record) in records.iter().enumerate() {
        let beyond_keep = match keep_count {
            Some(limit) => index >= limit as usize,
            None => false,
        };
        let expired = match older_than_days {
            Some(days) => {
                now_ms.saturating_sub(record.timestamp_ms) > i64::from(days).saturating_mul(DAY_MS)
            }
            None => false,
        };
        if beyond_keep || expired {
            match fs::remove_dir_all(root.join(&record.name)) {
                Ok(()) => {
                    deleted_backups = deleted_backups.saturating_add(1);
                    freed_bytes = freed_bytes.saturating_add(record.size_bytes);
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(CogxError::internal(format!(
                        "failed to remove backup directory: {error}"
                    ))
                    .into());
                }
            }
            continue;
        }
        kept.push(record_to_json(
            &record.name,
            record.timestamp_ms,
            &record.version,
            record.size_bytes,
        ));
    }
    write_index_values(root, &kept)?;
    Ok(BackupCleanupResult {
        deleted_backups,
        freed_bytes,
    })
}

// 读取索引原始数组；文件缺失或损坏时返回空列表。
fn read_index_values(root: &Path) -> Vec<Value> {
    fs::read_to_string(root.join(INDEX_FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<Value>>(&text).ok())
        .unwrap_or_default()
}

// 原子写入索引数组。
fn write_index_values(root: &Path, items: &[Value]) -> anyhow::Result<()> {
    write_json_atomic(&root.join(INDEX_FILE), &Value::Array(items.to_vec()))
}

// 把快照字段拼成索引对象。
fn record_to_json(name: &str, timestamp_ms: i64, version: &str, size_bytes: u64) -> Value {
    json!({
        "name": name,
        "timestamp_ms": timestamp_ms,
        "version": version,
        "size_bytes": size_bytes,
    })
}

// 解析单条索引记录；字段缺失或名称非法返回 None。
fn backup_record_from_json(value: &Value) -> Option<BackupRecord> {
    let name = value.get("name")?.as_str()?.to_string();
    if validate_backup_name(&name).is_err() {
        return None;
    }
    let timestamp_ms = value.get("timestamp_ms")?.as_i64()?;
    let version = value.get("version")?.as_str()?.to_string();
    let size_bytes = value.get("size_bytes").and_then(Value::as_u64).unwrap_or(0);
    Some(BackupRecord {
        name,
        timestamp_ms,
        version,
        size_bytes,
    })
}

// 按 `<时间戳>_<版本>` 解析目录名；不符合命名规则返回 None。
fn parse_backup_directory_name(name: &str) -> Option<(i64, String)> {
    let (timestamp, version) = name.split_once('_')?;
    if version.is_empty() {
        return None;
    }
    let timestamp_ms = timestamp.parse::<i64>().ok()?;
    if timestamp_ms < 0 {
        return None;
    }
    Some((timestamp_ms, version.to_string()))
}

// 按时间倒序排列快照，同一时间按名称倒序保证顺序稳定。
fn sort_backups(mut records: Vec<BackupRecord>) -> Vec<BackupRecord> {
    records.sort_by(|left, right| {
        right
            .timestamp_ms
            .cmp(&left.timestamp_ms)
            .then_with(|| right.name.cmp(&left.name))
    });
    records
}

// 判断路径是否为真实目录（不跟随符号链接）。
fn is_real_directory(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(metadata) => metadata.is_dir(),
        Err(_) => false,
    }
}

// 在父目录下分配一个不冲突的临时目录路径。
fn allocate_temp_directory(parent: &Path, base: &str) -> PathBuf {
    let mut candidate = parent.join(base);
    let mut suffix = 1u32;
    while candidate.exists() {
        candidate = parent.join(format!("{base}-{suffix}"));
        suffix = suffix.saturating_add(1);
    }
    candidate
}

#[cfg(test)]
mod tests;
