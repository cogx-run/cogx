//! 插件备份目录规则：在 `backups/<插件标识>/` 下生成带时间戳与版本号的唯一目录。

use std::fs;
use std::path::Path;
use std::path::PathBuf;

use serde_json::Value;
use serde_json::json;

use crate::file::write_json_atomic;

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

/// 向 `backups/<插件标识>/index.json` 追加一条快照记录；旧索引损坏时按空列表重写。
pub fn append_backup_index(
    root: &Path,
    name: &str,
    timestamp_ms: i64,
    version: &str,
    size_bytes: u64,
) -> anyhow::Result<()> {
    let path = root.join("index.json");
    let mut items: Vec<Value> = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<Value>>(&text).ok())
        .unwrap_or_default();
    items.push(json!({
        "name": name,
        "timestamp_ms": timestamp_ms,
        "version": version,
        "size_bytes": size_bytes,
    }));
    write_json_atomic(&path, &Value::Array(items))?;
    Ok(())
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::allocate_backup_directory;
    use crate::test_support::create_temp_root;

    // 覆盖：首次分配使用时间戳与版本，目录已存在时按序追加后缀。
    #[test]
    fn allocates_unique_backup_directories() -> anyhow::Result<()> {
        let root = create_temp_root("plugin-backup")?;
        let first = allocate_backup_directory(&root, 1000, "1.2.3");
        assert_eq!(first, root.join("1000_1.2.3"));
        std::fs::create_dir_all(&first)?;
        let second = allocate_backup_directory(&root, 1000, "1.2.3");
        assert_eq!(second, root.join("1000_1.2.3-1"));
        std::fs::create_dir_all(&second)?;
        assert_eq!(
            allocate_backup_directory(&root, 1000, "1.2.3"),
            root.join("1000_1.2.3-2")
        );
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
