//! 目录体积与最近修改时间统计：跳过符号链接，缺失路径按 0 处理。

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use crate::error::CogxError;

/// 递归统计目录或文件的字节数与最近修改时间（Unix 毫秒）。
///
/// 思路：用显式栈迭代遍历，跳过符号链接避免绕出根目录；路径不存在返回 `(0, None)`。
/// 单文件直接返回文件大小与 mtime；目录返回其中全部普通文件之和与最新 mtime。
pub fn directory_stats(path: &Path) -> anyhow::Result<(u64, Option<i64>)> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok((0, None)),
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to inspect path {}: {error}",
                path.display()
            ))
            .into());
        }
    };
    if metadata.file_type().is_symlink() {
        return Ok((0, None));
    }
    if metadata.is_file() {
        let modified = modified_millis(&metadata);
        return Ok((metadata.len(), modified));
    }
    if !metadata.is_dir() {
        return Ok((0, None));
    }
    let mut total = 0u64;
    let mut latest: Option<i64> = None;
    merge_latest(&mut latest, modified_millis(&metadata));
    let mut pending: Vec<PathBuf> = vec![path.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let entries = match fs::read_dir(&directory) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to scan directory {}: {error}",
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
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                pending.push(entry.path());
                continue;
            }
            if file_type.is_file() {
                let metadata = match entry.metadata() {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                total = total.saturating_add(metadata.len());
                merge_latest(&mut latest, modified_millis(&metadata));
            }
        }
    }
    Ok((total, latest))
}

// 读取文件或目录的修改时间并转成 Unix 毫秒。
fn modified_millis(metadata: &fs::Metadata) -> Option<i64> {
    let modified = metadata.modified().ok()?;
    let duration = modified.duration_since(UNIX_EPOCH).ok()?;
    Some(i64::try_from(duration.as_millis()).unwrap_or(i64::MAX))
}

// 合并最新修改时间：保留更大的那个。
fn merge_latest(latest: &mut Option<i64>, candidate: Option<i64>) {
    if let Some(value) = candidate {
        match latest {
            Some(current) if *current >= value => {}
            _ => *latest = Some(value),
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::directory_stats;
    use crate::test_support::create_temp_root;
    use std::fs;

    // 覆盖：目录统计累加普通文件字节并跳过符号链接，缺失路径返回零。
    #[test]
    fn counts_directory_files_and_skips_symlinks() -> anyhow::Result<()> {
        let root = create_temp_root("file-size")?;
        fs::create_dir_all(root.join("sub"))?;
        fs::write(root.join("a.txt"), b"12345")?;
        fs::write(root.join("sub").join("b.txt"), b"123")?;
        let (bytes, modified) = directory_stats(&root)?;
        assert_eq!(bytes, 8);
        assert!(modified.is_some());

        #[cfg(unix)]
        {
            let outside_root = create_temp_root("file-size-outside")?;
            let outside = outside_root.join("outside.txt");
            fs::write(&outside, b"outside-content")?;
            std::os::unix::fs::symlink(&outside, root.join("link.txt"))?;
            let (bytes, _) = directory_stats(&root)?;
            assert_eq!(bytes, 8);
            let _ = fs::remove_dir_all(&outside_root);
        }

        let missing = root.join("missing");
        assert_eq!(directory_stats(&missing)?, (0, None));
        let (single, single_modified) = directory_stats(&root.join("a.txt"))?;
        assert_eq!(single, 5);
        assert!(single_modified.is_some());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
