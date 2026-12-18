//! 工作区回收站：用户文件软删除、索引落盘、原路复原、彻底删除与体积统计。
//!
//! 目录结构：`.cogx/trash/index.json` 记录 `trash_name`、`original_path`、`deleted_at`；
//! 文件本体按 `<Unix 秒>-<序号>_<原名>` 存放在 `.cogx/trash/` 根下。
//! 索引缺失或损坏按空数组处理；写入先落盘成功再替换内存。

mod index;

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::contract::TrashEntryView;
use crate::error::CogxError;
use crate::file::join_relative_path;
use crate::file::validate_relative_path;
use crate::workspace::COGX_DIR_NAME;

use self::index::TRASH_INDEX_FILE;
use self::index::TrashRecord;
use self::index::load_records;
use self::index::persist_records;
use self::index::validate_trash_name;

/// 回收站体积提示阈值（字节）：超过后在控制中心标黄，由用户手动清理。
pub const TRASH_WARN_BYTES: u64 = 100 * 1024 * 1024;

/// 回收站内存状态：索引条目与加载警告。
struct TrashState {
    /// 当前索引条目，顺序为删除顺序。
    records: Vec<TrashRecord>,
    /// 加载阶段发现损坏或非法条目时的警告，供上层记日志。
    load_warning: Option<String>,
}

/// 回收站列表与总体积的一次性快照，避免界面查询重复遍历目录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrashSnapshot {
    /// 当前磁盘上仍存在的回收站条目。
    pub entries: Vec<TrashEntryView>,
    /// 全部条目占用字节数之和。
    pub size_bytes: u64,
}

/// 工作区回收站服务：一个工作区一个实例，内部串行化所有变更。
pub struct TrashService {
    /// 工作区根目录，复原时以它为基准。
    workspace_root: PathBuf,
    /// `.cogx/trash/` 目录。
    trash_root: PathBuf,
    /// `.cogx/trash/index.json` 路径。
    index_path: PathBuf,
    /// 索引内存镜像。
    state: Mutex<TrashState>,
}

impl TrashService {
    /// 加载工作区回收站：读取索引文件；缺失或损坏按空数组处理并记录警告。
    pub fn load(workspace_root: &Path) -> Self {
        let trash_root = workspace_root.join(COGX_DIR_NAME).join("trash");
        let index_path = trash_root.join(TRASH_INDEX_FILE);
        let (records, load_warning) = load_records(&index_path);
        Self {
            workspace_root: workspace_root.to_path_buf(),
            trash_root,
            index_path,
            state: Mutex::new(TrashState {
                records,
                load_warning,
            }),
        }
    }

    /// 加载阶段产生的警告文本，供上层记日志。
    pub fn load_warning(&self) -> Option<String> {
        let state = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        state.load_warning.clone()
    }

    /// 回收站目录路径。
    pub fn trash_root(&self) -> &Path {
        &self.trash_root
    }

    /// 一次遍历得到条目列表与总体积；缺失的磁盘对象自动忽略。
    pub fn snapshot(&self) -> TrashSnapshot {
        let state = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut entries: Vec<TrashEntryView> = Vec::new();
        let mut size_bytes: u64 = 0;
        for record in &state.records {
            let path = self.trash_root.join(&record.trash_name);
            if let Some(view) = build_view(record, &path) {
                size_bytes = size_bytes.saturating_add(view.size_bytes);
                entries.push(view);
            }
        }
        TrashSnapshot {
            entries,
            size_bytes,
        }
    }

    /// 列出回收站条目：按索引顺序返回磁盘上仍存在的条目。
    pub fn list(&self) -> Vec<TrashEntryView> {
        self.snapshot().entries
    }

    /// 回收站当前占用的总字节数（按索引登记条目统计，缺失文件忽略）。
    pub fn size_bytes(&self) -> u64 {
        self.snapshot().size_bytes
    }

    /// 把工作区内的用户文件或目录移入回收站（软删除）。
    ///
    /// 路径经统一相对路径校验与符号链接检查；索引先原子落盘成功再更新内存，
    /// 失败时尝试把已移动的文件搬回原位。
    pub fn soft_delete(&self, relative_path: &str, now_ms: i64) -> anyhow::Result<TrashEntryView> {
        let validated = validate_relative_path(relative_path)?;
        let source = join_relative_path(&self.workspace_root, &validated);
        let metadata = match fs::symlink_metadata(&source) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(CogxError::not_found(format!(
                    "path not found for trash delete: {validated}"
                ))
                .into());
            }
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect path for trash delete: {error}"
                ))
                .into());
            }
        };
        if metadata.file_type().is_symlink() {
            return Err(CogxError::invalid_argument("symlink cannot be moved into trash").into());
        }
        if !metadata.is_dir() && !metadata.is_file() {
            return Err(
                CogxError::invalid_argument("unsupported file type for trash delete").into(),
            );
        }
        let Some(original_name) = validated.rsplit('/').next() else {
            return Err(CogxError::invalid_argument("path has no file name").into());
        };
        let mut state = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let seconds = now_ms.div_euclid(1000).max(0);
        let trash_name = next_trash_name(&self.trash_root, &state.records, seconds, original_name);
        fs::create_dir_all(&self.trash_root).map_err(|error| {
            CogxError::internal(format!("failed to create trash directory: {error}"))
        })?;
        let trash_path = self.trash_root.join(&trash_name);
        fs::rename(&source, &trash_path).map_err(|error| {
            CogxError::internal(format!("failed to move path into trash: {error}"))
        })?;
        let record = TrashRecord {
            trash_name: trash_name.clone(),
            original_path: validated,
            deleted_at: now_ms,
        };
        let mut next = state.records.clone();
        next.push(record.clone());
        if let Err(error) = self.persist(&next) {
            let _ = fs::rename(&trash_path, &source);
            return Err(error);
        }
        state.records = next;
        let Some(view) = build_view(&record, &trash_path) else {
            return Err(CogxError::internal("trash entry disappeared after move").into());
        };
        Ok(view)
    }

    /// 把指定回收站条目按原路径搬回工作区；原目录缺失自动重建，原位被占用时不覆盖。
    pub fn restore(&self, trash_name: &str) -> anyhow::Result<TrashEntryView> {
        validate_trash_name(trash_name)?;
        let mut state = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let Some(index) = state
            .records
            .iter()
            .position(|item| item.trash_name == trash_name)
        else {
            return Err(CogxError::not_found("trash entry not found").into());
        };
        let record = state.records[index].clone();
        let validated = validate_relative_path(&record.original_path)?;
        let trash_path = self.trash_root.join(&record.trash_name);
        match fs::symlink_metadata(&trash_path) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(
                        CogxError::invalid_argument("trash entry must not be a symlink").into(),
                    );
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return Err(CogxError::not_found("trash entry file is missing").into());
            }
            Err(error) => {
                return Err(
                    CogxError::internal(format!("failed to inspect trash entry: {error}")).into(),
                );
            }
        }
        let target = join_relative_path(&self.workspace_root, &validated);
        match fs::symlink_metadata(&target) {
            Ok(_) => {
                return Err(CogxError::invalid_argument(
                    "target path already exists; rename and retry",
                )
                .into());
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to inspect restore target: {error}"
                ))
                .into());
            }
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                CogxError::internal(format!("failed to recreate restore directory: {error}"))
            })?;
        }
        fs::rename(&trash_path, &target).map_err(|error| {
            CogxError::internal(format!("failed to restore trash entry: {error}"))
        })?;
        let mut next = state.records.clone();
        next.remove(index);
        if let Err(error) = self.persist(&next) {
            let _ = fs::rename(&target, &trash_path);
            return Err(error);
        }
        state.records = next;
        let Some(view) = build_view(&record, &target) else {
            return Err(CogxError::internal("restored entry disappeared").into());
        };
        Ok(view)
    }

    /// 彻底删除某个回收站条目（不可恢复）；条目不存在时返回 false 且不写盘。
    pub fn purge(&self, trash_name: &str) -> anyhow::Result<bool> {
        validate_trash_name(trash_name)?;
        let mut state = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let Some(index) = state
            .records
            .iter()
            .position(|item| item.trash_name == trash_name)
        else {
            return Ok(false);
        };
        let trash_path = self.trash_root.join(trash_name);
        remove_trash_path(&trash_path)?;
        let mut next = state.records.clone();
        next.remove(index);
        self.persist(&next)?;
        state.records = next;
        Ok(true)
    }

    /// 清空回收站：删除全部条目本体并把索引写回空数组；返回清理的条目数。
    pub fn empty(&self) -> anyhow::Result<u64> {
        let mut state = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut removed: u64 = 0;
        match fs::read_dir(&self.trash_root) {
            Ok(entries) => {
                for entry in entries {
                    let entry = entry.map_err(|error| {
                        CogxError::internal(format!("failed to read trash entry: {error}"))
                    })?;
                    let file_name = entry.file_name();
                    let Some(name) = file_name.to_str() else {
                        continue;
                    };
                    if name == TRASH_INDEX_FILE {
                        continue;
                    }
                    remove_trash_path(&entry.path())?;
                    removed += 1;
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to read trash directory: {error}"
                ))
                .into());
            }
        }
        self.persist(&[])?;
        state.records.clear();
        Ok(removed)
    }

    // 原子写回索引文件；先落盘成功再由调用方替换内存。
    fn persist(&self, records: &[TrashRecord]) -> anyhow::Result<()> {
        fs::create_dir_all(&self.trash_root).map_err(|error| {
            CogxError::internal(format!("failed to create trash directory: {error}"))
        })?;
        persist_records(&self.index_path, records)
    }
}

// 生成 `<时间戳>-<序号>_<原名>`：同一秒同名文件序号递增，直到索引与磁盘都不冲突。
fn next_trash_name(
    trash_root: &Path,
    records: &[TrashRecord],
    seconds: i64,
    original_name: &str,
) -> String {
    let mut sequence: u64 = 1;
    loop {
        let candidate = format!("{seconds}-{sequence}_{original_name}");
        let in_index = records.iter().any(|item| item.trash_name == candidate);
        let on_disk = fs::symlink_metadata(trash_root.join(&candidate)).is_ok();
        if !in_index && !on_disk {
            return candidate;
        }
        sequence = sequence.saturating_add(1);
    }
}

// 由索引条目与磁盘对象拼出视图；对象缺失时返回 None。
fn build_view(record: &TrashRecord, path: &Path) -> Option<TrashEntryView> {
    let metadata = fs::symlink_metadata(path).ok()?;
    let is_directory = metadata.is_dir();
    let size_bytes = if is_directory {
        path_size(path)
    } else {
        metadata.len()
    };
    Some(TrashEntryView {
        trash_name: record.trash_name.clone(),
        original_path: record.original_path.clone(),
        deleted_at: record.deleted_at,
        is_directory,
        size_bytes,
    })
}

// 计算文件或目录占用字节数；目录递归统计，缺失路径返回 0。
fn path_size(path: &Path) -> u64 {
    let metadata = match fs::symlink_metadata(path) {
        Ok(value) => value,
        Err(_) => return 0,
    };
    if metadata.file_type().is_symlink() {
        return 0;
    }
    if metadata.is_file() {
        return metadata.len();
    }
    if !metadata.is_dir() {
        return 0;
    }
    let entries = match fs::read_dir(path) {
        Ok(value) => value,
        Err(_) => return 0,
    };
    let mut total: u64 = 0;
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        total = total.saturating_add(path_size(&entry.path()));
    }
    total
}

// 删除回收站内的对象本体：目录递归删、文件删文件，不存在视为成功。
fn remove_trash_path(path: &Path) -> anyhow::Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
        Err(error) => {
            return Err(
                CogxError::internal(format!("failed to inspect trash entry: {error}")).into(),
            );
        }
    };
    if metadata.is_dir() && !metadata.file_type().is_symlink() {
        fs::remove_dir_all(path).map_err(|error| {
            CogxError::internal(format!("failed to remove trash directory: {error}"))
        })?;
        return Ok(());
    }
    fs::remove_file(path).map_err(|error| {
        CogxError::internal(format!("failed to remove trash file: {error}")).into()
    })
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
