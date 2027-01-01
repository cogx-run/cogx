//! 目录写入事务助手：暂存替换与失败回滚，供导入、克隆、备份回退共用。

use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;

use crate::error::CogxError;
use crate::file::copy::copy_directory_tree;

/// 目录写入回滚守卫：登记本次新建的目录，未提交前 drop 会按逆序清理。
///
/// 用于多目录写入（如插件克隆同时创建代码与数据目录）；任一步失败直接返回错误即可，
/// 已登记目录由 Drop 自动清理，成功后调用 `commit` 保留结果。
#[derive(Debug, Default)]
pub struct DirectoryRollback {
    created: Vec<PathBuf>,
    committed: bool,
}

impl DirectoryRollback {
    /// 创建空守卫。
    pub fn new() -> Self {
        Self::default()
    }

    /// 登记一个由本次操作创建的目录；失败回滚时会被删除。
    pub fn track(&mut self, path: PathBuf) {
        self.created.push(path);
    }

    /// 提交事务：不再清理已登记目录。
    pub fn commit(&mut self) {
        self.committed = true;
    }

    /// 立即回滚：按登记逆序删除目录，忽略清理错误。
    pub fn rollback(&mut self) {
        for path in self.created.iter().rev() {
            let _ = fs::remove_dir_all(path);
        }
        self.created.clear();
        self.committed = true;
    }
}

impl Drop for DirectoryRollback {
    fn drop(&mut self) {
        if !self.committed {
            self.rollback();
        }
    }
}

/// 用源目录内容替换目标目录：先复制到同级暂存目录，再整体换入，失败保留原目标。
///
/// 步骤：复制到 `.cogx-restore-new-*` 暂存目录 → 目标存在则改名到 `.cogx-restore-old-*`
/// → 暂存目录改名到目标 → 删除旧目录；任一步失败清理暂存并在必要时恢复旧目录。
pub fn replace_directory_from(source: &Path, target_dir: &Path) -> anyhow::Result<()> {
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
    if let Err(error) = copy_directory_tree(source, &staged) {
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

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::DirectoryRollback;
    use super::replace_directory_from;
    use crate::test_support::create_temp_root;
    use cogx_fs as fs;

    // 覆盖：替换目录时用源内容覆盖旧目标，暂存目录不残留。
    #[test]
    fn replaces_existing_directory_atomically() -> anyhow::Result<()> {
        let root = create_temp_root("file-transaction-replace")?;
        let source = root.join("source");
        let target = root.join("target");
        fs::create_dir_all(&source)?;
        fs::write(source.join("index.html"), "new")?;
        fs::create_dir_all(&target)?;
        fs::write(target.join("index.html"), "old")?;
        fs::write(target.join("stale.txt"), "stale")?;

        replace_directory_from(&source, &target)?;
        assert_eq!(fs::read_to_string(target.join("index.html"))?, "new");
        assert!(!target.join("stale.txt").exists());
        let leftovers: Vec<String> = fs::read_dir(&root)?
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.starts_with(".cogx-restore"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：源目录缺失时替换失败且旧目标保持不变。
    #[test]
    fn missing_source_keeps_target_untouched() -> anyhow::Result<()> {
        let root = create_temp_root("file-transaction-missing")?;
        let target = root.join("target");
        fs::create_dir_all(&target)?;
        fs::write(target.join("index.html"), "keep")?;
        assert!(replace_directory_from(&root.join("missing"), &target).is_err());
        assert_eq!(fs::read_to_string(target.join("index.html"))?, "keep");
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：回滚守卫未提交时清理登记目录，提交后保留。
    #[test]
    fn rollback_guard_cleans_only_uncommitted_directories() -> anyhow::Result<()> {
        let root = create_temp_root("file-transaction-guard")?;
        let first = root.join("first");
        let second = root.join("second");
        fs::create_dir_all(&first)?;
        fs::create_dir_all(&second)?;
        {
            let mut guard = DirectoryRollback::new();
            guard.track(first.clone());
            guard.commit();
        }
        assert!(first.exists());
        {
            let mut guard = DirectoryRollback::new();
            guard.track(second.clone());
        }
        assert!(!second.exists());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
