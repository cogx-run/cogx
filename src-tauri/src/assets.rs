//! 内置资源内嵌与首次启动解压：发布构建不依赖外挂资源目录。
//!
//! 构建脚本把 `assets/` 编进二进制并生成内容摘要；启动时只比较
//! `~/.cogx_global/assets/assets-digest` 与内嵌摘要，缺失或不一致时重新解压覆盖。

use std::fs;
use std::path::Path;

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

const DIGEST_FILE: &str = "assets-digest";
const TEMP_DIR_NAME: &str = ".assets.tmp";
const BACKUP_DIR_NAME: &str = ".assets.old";

/// 摘要一致时直接使用已有资源；摘要缺失或不一致时解压并原子替换目标目录。
pub fn ensure_extracted(target: &Path) -> anyhow::Result<()> {
    let previous = read_digest(target);
    if previous.as_deref() == Some(DIGEST) {
        return Ok(());
    }
    match previous {
        Some(value) => {
            eprintln!("[cogx] built-in assets digest changed ({value} -> {DIGEST}), re-extracting")
        }
        None => eprintln!("[cogx] built-in assets digest missing, extracting {DIGEST}"),
    }
    extract_assets(target)?;
    eprintln!("[cogx] built-in assets ready: {DIGEST}");
    Ok(())
}

// 读取目标目录里的摘要标记。
fn read_digest(target: &Path) -> Option<String> {
    fs::read_to_string(target.join(DIGEST_FILE))
        .ok()
        .map(|value| value.trim().to_string())
}

// 解压全部内嵌资源到临时目录，写入摘要后原子替换目标目录。
fn extract_assets(target: &Path) -> anyhow::Result<()> {
    let parent = target
        .parent()
        .ok_or_else(|| anyhow::anyhow!("assets target has no parent directory"))?;
    fs::create_dir_all(parent)?;
    let temp = parent.join(TEMP_DIR_NAME);
    if temp.exists() {
        fs::remove_dir_all(&temp)?;
    }
    fs::create_dir_all(&temp)?;
    for asset in ASSETS {
        let path = temp.join(asset.path);
        if let Some(directory) = path.parent() {
            fs::create_dir_all(directory)?;
        }
        fs::write(&path, asset.bytes)?;
    }
    fs::write(temp.join(DIGEST_FILE), DIGEST)?;

    let backup = parent.join(BACKUP_DIR_NAME);
    if backup.exists()
        && let Err(error) = fs::remove_dir_all(&backup)
    {
        eprintln!(
            "[cogx] failed to clean stale assets backup {}: {error}",
            backup.display()
        );
    }
    if target.exists() {
        fs::rename(target, &backup)?;
    }
    if let Err(error) = fs::rename(&temp, target) {
        if backup.exists() {
            let _ = fs::rename(&backup, target);
        }
        let _ = fs::remove_dir_all(&temp);
        return Err(error.into());
    }
    if backup.exists()
        && let Err(error) = fs::remove_dir_all(&backup)
    {
        eprintln!(
            "[cogx] failed to remove assets backup {}: {error}",
            backup.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::DIGEST;
    use super::ensure_extracted;
    use std::fs;
    use std::path::PathBuf;
    use std::time::SystemTime;
    use std::time::UNIX_EPOCH;

    // 构造独立临时目录，避免并行测试互相踩到。
    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("cogx-{name}-{}-{nanos}", std::process::id()))
    }

    // 覆盖：首次解压生成全部内置资源与摘要，摘要一致时直接跳过、不再校验文件。
    #[test]
    fn extracts_once_and_reuses_matching_digest() -> anyhow::Result<()> {
        let root = temp_dir("assets-ok");
        let target = root.join("assets");
        ensure_extracted(&target)?;
        assert!(target.join("i18n").join("zh-cn.json").is_file());
        assert!(
            target
                .join("ui")
                .join("built-in.origin")
                .join("index.html")
                .is_file()
        );
        assert!(target.join("system").join("cogx-base.css").is_file());
        assert_eq!(
            fs::read_to_string(target.join("assets-digest"))?.trim(),
            DIGEST
        );

        fs::write(target.join("custom.txt"), "keep")?;
        fs::remove_file(target.join("i18n").join("en.json"))?;
        ensure_extracted(&target)?;
        assert!(target.join("custom.txt").is_file());
        assert!(!target.join("i18n").join("en.json").exists());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：摘要不一致时重新解压覆盖，清掉旧内容并恢复缺失文件。
    #[test]
    fn reextracts_when_digest_differs() -> anyhow::Result<()> {
        let root = temp_dir("assets-refresh");
        let target = root.join("assets");
        ensure_extracted(&target)?;
        fs::write(target.join("assets-digest"), "stale")?;
        fs::remove_file(target.join("i18n").join("zh-cn.json"))?;
        fs::write(target.join("old.txt"), "old")?;
        ensure_extracted(&target)?;
        assert_eq!(
            fs::read_to_string(target.join("assets-digest"))?.trim(),
            DIGEST
        );
        assert!(target.join("i18n").join("zh-cn.json").is_file());
        assert!(!target.join("old.txt").exists());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：摘要文件缺失时重新解压并写回摘要。
    #[test]
    fn reextracts_when_digest_missing() -> anyhow::Result<()> {
        let root = temp_dir("assets-missing-digest");
        let target = root.join("assets");
        ensure_extracted(&target)?;
        fs::remove_file(target.join("assets-digest"))?;
        fs::write(target.join("old.txt"), "old")?;
        ensure_extracted(&target)?;
        assert_eq!(
            fs::read_to_string(target.join("assets-digest"))?.trim(),
            DIGEST
        );
        assert!(!target.join("old.txt").exists());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
