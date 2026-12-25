// 源码导入管线单元测试：覆盖会话记录、启动扫描、zip 解压准备、命名追号、HTML 与目录导入、失败回滚。

use super::ImportKind;
use super::ImportSessionStatus;
use super::content_dir;
use super::create_session;
use super::raw_file_path;
use super::save_session_meta;
use crate::test_support::write_zip;
use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;

mod path;
mod sessions;
mod theme_import;
mod validation;
mod zip_import;

// 准备一个最小工作区目录：含 `.cogx/plugins`。
fn create_workspace_dir(root: &Path) -> anyhow::Result<PathBuf> {
    let workspace = root.join("workspace");
    fs::create_dir_all(workspace.join(".cogx").join("plugins"))?;
    Ok(workspace)
}

// 在导入缓存区构造一个处于 uploaded 状态的 zip 会话。
fn create_zip_session(
    import_root: &Path,
    source_name: &str,
    entries: &[(&str, &[u8])],
    now_ms: i64,
) -> anyhow::Result<String> {
    let (staging_id, mut meta) =
        create_session(import_root, ImportKind::Zip, source_name, None, now_ms)?;
    let Some(raw_path) = raw_file_path(import_root, &staging_id, ImportKind::Zip)? else {
        return Err(anyhow::anyhow!("missing zip raw path"));
    };
    write_zip(&raw_path, entries)?;
    let size = fs::metadata(&raw_path)?.len();
    meta.status = ImportSessionStatus::Uploaded;
    meta.size_bytes = size;
    meta.file_count = 1;
    meta.updated_at = now_ms;
    save_session_meta(import_root, &staging_id, &meta)?;
    Ok(staging_id)
}

// 在导入缓存区构造一个目录上传会话，文件按相对路径写入 content。
fn create_directory_session(
    import_root: &Path,
    source_name: &str,
    files: &[(&str, &[u8])],
    now_ms: i64,
) -> anyhow::Result<String> {
    let (staging_id, mut meta) = create_session(
        import_root,
        ImportKind::Directory,
        source_name,
        None,
        now_ms,
    )?;
    let content = content_dir(import_root, &staging_id)?;
    let mut total: u64 = 0;
    for (relative, bytes) in files {
        let mut target = content.clone();
        for segment in relative.split('/') {
            target.push(segment);
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target, bytes)?;
        total = total.saturating_add(bytes.len() as u64);
    }
    meta.size_bytes = total;
    meta.file_count = files.len() as u64;
    meta.updated_at = now_ms;
    save_session_meta(import_root, &staging_id, &meta)?;
    Ok(staging_id)
}
