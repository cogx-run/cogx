use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use crate::error::CogxError;

/// 目标路径到串行锁的映射表；写完后空条目会被回收。
type PathLockTable = HashMap<PathBuf, Arc<Mutex<()>>>;

/// 临时文件名自增序号，保证同进程并发写不会撞名。
static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// 原子写入：同目录唯一临时文件写入并 `sync_all`，再 `rename` 替换目标。
///
/// 任何一步失败都会清理临时文件，读取方不会看到半截内容；父目录不存在时自动创建。
pub fn write_atomic(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let file_name = match path.file_name() {
        Some(value) => value.to_string_lossy().into_owned(),
        None => {
            return Err(
                CogxError::invalid_argument("target file path must include a file name").into(),
            );
        }
    };
    let parent = match path.parent() {
        Some(value) if !value.as_os_str().is_empty() => value.to_path_buf(),
        _ => PathBuf::from("."),
    };
    fs::create_dir_all(&parent).map_err(|error| {
        CogxError::internal(format!(
            "failed to create parent directory {}: {error}",
            parent.display()
        ))
    })?;
    let counter = TEMP_FILE_COUNTER.fetch_add(1, Ordering::SeqCst);
    let temp_name = format!(".{file_name}.cogx-tmp-{}-{counter}", std::process::id());
    let temp_path = parent.join(temp_name);
    if let Err(error) = write_temp_file(&temp_path, bytes) {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }
    if let Err(error) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(CogxError::internal(format!(
            "failed to replace target file {}: {error}",
            path.display()
        ))
        .into());
    }
    Ok(())
}

// 创建临时文件并完整写入字节，最后 `sync_all` 确保落盘后再重命名。
fn write_temp_file(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let mut file = fs::File::create(path).map_err(|error| {
        CogxError::internal(format!(
            "failed to create temp file {}: {error}",
            path.display()
        ))
    })?;
    file.write_all(bytes).map_err(|error| {
        CogxError::internal(format!(
            "failed to write temp file {}: {error}",
            path.display()
        ))
    })?;
    file.sync_all().map_err(|error| {
        CogxError::internal(format!(
            "failed to sync temp file {}: {error}",
            path.display()
        ))
    })?;
    Ok(())
}

/// 按目标路径串行化写入的原子写入器。
///
/// 同一路径的并发写按到达顺序依次覆盖，后到的覆盖先到的；不同路径互不阻塞。
#[derive(Debug, Default)]
pub struct AtomicFileWriter {
    locks: Mutex<PathLockTable>,
}

impl AtomicFileWriter {
    /// 创建空的原子写入器。
    pub fn new() -> Self {
        Self {
            locks: Mutex::new(HashMap::new()),
        }
    }

    /// 取目标路径对应的串行锁；同一路径返回同一个 `Arc<Mutex<()>>`。
    fn lock_for(&self, path: &Path) -> Arc<Mutex<()>> {
        let mut locks = match self.locks.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(existing) = locks.get(path) {
            return Arc::clone(existing);
        }
        let lock = Arc::new(Mutex::new(()));
        locks.insert(path.to_path_buf(), Arc::clone(&lock));
        lock
    }

    /// 先获取目标路径的串行锁，再执行同目录临时文件替换。
    pub fn write(&self, path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
        let lock = self.lock_for(path);
        let result = {
            let _guard = match lock.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            write_atomic(path, bytes)
        };
        // 写完释放锁并从锁表移除空条目，避免长运行期间锁表无界增长。
        let mut locks = match self.locks.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let removable = match locks.get(path) {
            Some(existing) => Arc::ptr_eq(existing, &lock) && Arc::strong_count(existing) == 2,
            None => false,
        };
        if removable {
            locks.remove(path);
        }
        result
    }

    /// 当前锁表条目数，供测试确认写完后锁会被回收。
    pub fn tracked_lock_count(&self) -> usize {
        match self.locks.lock() {
            Ok(guard) => guard.len(),
            Err(poisoned) => poisoned.into_inner().len(),
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
