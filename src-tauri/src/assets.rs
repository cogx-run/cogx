//! 内置资源内嵌与首次启动解压：发布构建不依赖外挂资源目录。
//!
//! 构建脚本把 `assets/` 编进二进制并生成内容摘要；启动时比较
//! `~/.cogx_global/assets/.cogx-digest` 并校验必需文件存在性，摘要不一致、
//! 缺失或校验失败时重新解压覆盖。

use std::fs;
use std::path::Path;

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

const DIGEST_FILE: &str = ".cogx-digest";
const TEMP_DIR_NAME: &str = ".assets.tmp";
const BACKUP_DIR_NAME: &str = ".assets.old";

/// 发布构建解压后必须存在的随包资源（相对资源根目录）；内置 UI 5 个页面单独校验。
const REQUIRED_ASSET_FILES: [&str; 4] = [
    "i18n/zh-cn.json",
    "i18n/en.json",
    "plugin-api/plugin-api-http.min.js",
    "plugin-api/plugin-api-ipc.min.js",
];

/// 确保目标目录与内嵌资源摘要一致且必需文件齐全；否则解压并原子替换目标目录。
pub fn ensure_extracted(target: &Path) -> anyhow::Result<()> {
    if read_digest(target).as_deref() == Some(DIGEST) {
        if validate_assets_root(target).is_ok() {
            return Ok(());
        }
        eprintln!("[cogx] built-in assets incomplete, re-extracting");
    }
    extract_assets(target)
}

// 校验资源根目录必需文件与内置 UI 页面入口齐全；与 UI 包校验共用同一套存在性规则。
fn validate_assets_root(target: &Path) -> anyhow::Result<()> {
    cogx_core::validate_required_files(target, &REQUIRED_ASSET_FILES, "built-in asset")?;
    cogx_core::validate_ui_directory(&target.join("ui").join("built-in.origin"))
}

// 读取目标目录里的摘要标记。
fn read_digest(target: &Path) -> Option<String> {
    fs::read_to_string(target.join(DIGEST_FILE))
        .ok()
        .map(|value| value.trim().to_string())
}

// 解压全部内嵌资源到临时目录，校验必需文件后替换目标目录。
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
    if let Err(error) = validate_assets_root(&temp) {
        let _ = fs::remove_dir_all(&temp);
        return Err(anyhow::anyhow!(
            "extracted assets validation failed: {error}"
        ));
    }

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

    // 覆盖：首次解压生成全部内置资源与摘要，摘要一致时跳过重复解压。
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
        assert_eq!(
            fs::read_to_string(target.join(".cogx-digest"))?.trim(),
            DIGEST
        );

        fs::write(target.join("custom.txt"), "keep")?;
        ensure_extracted(&target)?;
        assert!(target.join("custom.txt").is_file());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：摘要不一致时重新解压覆盖，清掉旧内容并恢复缺失文件。
    #[test]
    fn reextracts_when_digest_differs() -> anyhow::Result<()> {
        let root = temp_dir("assets-refresh");
        let target = root.join("assets");
        ensure_extracted(&target)?;
        fs::write(target.join(".cogx-digest"), "stale")?;
        fs::remove_file(target.join("i18n").join("zh-cn.json"))?;
        fs::write(target.join("old.txt"), "old")?;
        ensure_extracted(&target)?;
        assert_eq!(
            fs::read_to_string(target.join(".cogx-digest"))?.trim(),
            DIGEST
        );
        assert!(target.join("i18n").join("zh-cn.json").is_file());
        assert!(!target.join("old.txt").exists());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：摘要一致但必需文件或 UI 页面缺失时仍重新解压恢复。
    #[test]
    fn reextracts_when_required_files_missing_despite_digest() -> anyhow::Result<()> {
        let root = temp_dir("assets-missing");
        let target = root.join("assets");
        ensure_extracted(&target)?;
        fs::remove_file(target.join("i18n").join("en.json"))?;
        fs::remove_file(
            target
                .join("ui")
                .join("built-in.origin")
                .join("dialog.html"),
        )?;
        ensure_extracted(&target)?;
        assert!(target.join("i18n").join("en.json").is_file());
        assert!(
            target
                .join("ui")
                .join("built-in.origin")
                .join("dialog.html")
                .is_file()
        );
        assert_eq!(
            fs::read_to_string(target.join(".cogx-digest"))?.trim(),
            DIGEST
        );
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
