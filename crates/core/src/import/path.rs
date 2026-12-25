//! 本地路径导入：原生选择器拿到路径后由 Rust 直接读盘并创建暂存会话。
//!
//! 与 HTTP 上传产出的会话结构、后续 `prepare`/`commit` 管线完全一致；拖入场景仍走上传。

use std::path::Path;
use std::path::PathBuf;

use cogx_fs as fs;

use crate::error::CogxError;
use crate::file::is_hidden_name;
use crate::file::validate_relative_path;
use crate::plugin::RESERVED_API_SEGMENT;

use super::ImportProgress;
use super::ImportProgressPhase;
use super::extract::extract_zip_safely;
use super::session::ImportKind;
use super::session::ImportSessionStatus;
use super::session::UploadSessionMeta;
use super::session::content_dir;
use super::session::create_session;
use super::session::raw_file_path;
use super::session::save_session_meta;
use super::session::session_dir;
use super::validate_source_name;

/// 目录复制的累计统计：用于写入会话记录的字节数与文件数。
#[derive(Default)]
struct CopyStats {
    bytes: u64,
    files: u64,
}

/// 从本地路径创建就绪的暂存会话：目录直接复制，zip 解压，单个 HTML 落原始文件。
///
/// 只接受常规文件（`.zip` / `.html` / `.htm`）与真实目录，符号链接与其它类型一律拒绝；
/// 目录内部跳过隐藏项、`__MACOSX` 与符号链接，保留路径 `__plugin_api` 直接报错。
pub fn create_path_session(
    import_root: &Path,
    source_path: &Path,
    now_ms: i64,
    on_progress: &mut dyn FnMut(&str, ImportProgress),
) -> anyhow::Result<(String, UploadSessionMeta)> {
    let metadata = fs::symlink_metadata(source_path).map_err(|error| {
        CogxError::invalid_argument(format!("import source is not accessible: {error}"))
    })?;
    if metadata.file_type().is_symlink() {
        return Err(CogxError::invalid_argument("import source must not be a symlink").into());
    }
    if metadata.is_dir() {
        return create_directory_session(import_root, source_path, now_ms);
    }
    if !metadata.is_file() {
        return Err(CogxError::invalid_argument(
            "import source must be a regular file or directory",
        )
        .into());
    }
    let source_name = source_name_of(source_path)?;
    let extension = source_path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "zip" => create_zip_session(
            import_root,
            source_path,
            &source_name,
            metadata.len(),
            now_ms,
            on_progress,
        ),
        "html" | "htm" => create_html_session(
            import_root,
            source_path,
            &source_name,
            metadata.len(),
            now_ms,
        ),
        _ => Err(CogxError::invalid_argument(
            "import source must be a .zip file, .html file or directory",
        )
        .into()),
    }
}

// 取路径最后一段并校验为合法来源名；非 UTF-8 名称直接拒绝。
fn source_name_of(path: &Path) -> anyhow::Result<String> {
    let Some(name) = path.file_name().and_then(|value| value.to_str()) else {
        return Err(CogxError::invalid_argument("import source name must be valid UTF-8").into());
    };
    validate_source_name(name)
}

// zip 文件路径导入：直接从源包解压到会话 content，不复制原始包。
fn create_zip_session(
    import_root: &Path,
    source_path: &Path,
    source_name: &str,
    source_size: u64,
    now_ms: i64,
    on_progress: &mut dyn FnMut(&str, ImportProgress),
) -> anyhow::Result<(String, UploadSessionMeta)> {
    let (staging_id, mut meta) = create_session(
        import_root,
        ImportKind::Zip,
        source_name,
        Some(source_size),
        now_ms,
    )?;
    let content = content_dir(import_root, &staging_id)?;
    meta.status = ImportSessionStatus::Extracting;
    meta.updated_at = now_ms;
    save_session_meta(import_root, &staging_id, &meta)?;
    let mut callback = |current: u64, total: u64| {
        on_progress(
            &staging_id,
            ImportProgress {
                phase: ImportProgressPhase::Extracting,
                current,
                total,
            },
        );
    };
    if let Err(error) = extract_zip_safely(source_path, &content, &mut callback) {
        remove_session_dir(import_root, &staging_id);
        return Err(error);
    }
    meta.status = ImportSessionStatus::Extracted;
    meta.size_bytes = source_size;
    meta.file_count = 1;
    meta.error = None;
    meta.updated_at = now_ms;
    if let Err(error) = save_session_meta(import_root, &staging_id, &meta) {
        remove_session_dir(import_root, &staging_id);
        return Err(error);
    }
    Ok((staging_id, meta))
}

// 单个 HTML 文件路径导入：复制到会话原始文件位置，后续与上传导入共用同一管线。
fn create_html_session(
    import_root: &Path,
    source_path: &Path,
    source_name: &str,
    source_size: u64,
    now_ms: i64,
) -> anyhow::Result<(String, UploadSessionMeta)> {
    let (staging_id, mut meta) = create_session(
        import_root,
        ImportKind::Html,
        source_name,
        Some(source_size),
        now_ms,
    )?;
    let Some(raw_path) = raw_file_path(import_root, &staging_id, ImportKind::Html)? else {
        remove_session_dir(import_root, &staging_id);
        return Err(CogxError::internal("missing html staging file path").into());
    };
    if let Err(error) = fs::copy(source_path, &raw_path) {
        remove_session_dir(import_root, &staging_id);
        return Err(
            CogxError::internal(format!("failed to copy html import source: {error}")).into(),
        );
    }
    meta.status = ImportSessionStatus::Extracted;
    meta.size_bytes = source_size;
    meta.file_count = 1;
    meta.updated_at = now_ms;
    if let Err(error) = save_session_meta(import_root, &staging_id, &meta) {
        remove_session_dir(import_root, &staging_id);
        return Err(error);
    }
    Ok((staging_id, meta))
}

// 目录路径导入：递归复制目录内容到会话 content，跳过隐藏项、__MACOSX 与符号链接。
fn create_directory_session(
    import_root: &Path,
    source_path: &Path,
    now_ms: i64,
) -> anyhow::Result<(String, UploadSessionMeta)> {
    let source_name = source_name_of(source_path)?;
    let (staging_id, mut meta) = create_session(
        import_root,
        ImportKind::Directory,
        &source_name,
        None,
        now_ms,
    )?;
    let content = content_dir(import_root, &staging_id)?;
    let mut stats = CopyStats::default();
    if let Err(error) = copy_directory_contents(source_path, &content, &mut stats) {
        remove_session_dir(import_root, &staging_id);
        return Err(error);
    }
    meta.status = ImportSessionStatus::Extracted;
    meta.size_bytes = stats.bytes;
    meta.file_count = stats.files;
    meta.updated_at = now_ms;
    if let Err(error) = save_session_meta(import_root, &staging_id, &meta) {
        remove_session_dir(import_root, &staging_id);
        return Err(error);
    }
    Ok((staging_id, meta))
}

// 复制目录内容：使用显式栈遍历，跳过隐藏项与符号链接，校验相对路径与保留段。
fn copy_directory_contents(
    source_root: &Path,
    content_root: &Path,
    stats: &mut CopyStats,
) -> anyhow::Result<()> {
    let mut stack: Vec<(PathBuf, String)> = vec![(source_root.to_path_buf(), String::new())];
    while let Some((directory, prefix)) = stack.pop() {
        let entries = fs::read_dir(&directory).map_err(|error| {
            CogxError::internal(format!("failed to read import directory: {error}"))
        })?;
        for entry in entries {
            let entry = entry.map_err(|error| {
                CogxError::internal(format!("failed to read import directory entry: {error}"))
            })?;
            let file_name = match entry.file_name().into_string() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if file_name == "__MACOSX" || is_hidden_name(&file_name) {
                continue;
            }
            let file_type = entry.file_type().map_err(|error| {
                CogxError::internal(format!("failed to inspect import source entry: {error}"))
            })?;
            if file_type.is_symlink() {
                continue;
            }
            let relative = if prefix.is_empty() {
                file_name
            } else {
                format!("{prefix}/{file_name}")
            };
            if relative
                .split('/')
                .any(|segment| segment == RESERVED_API_SEGMENT)
            {
                return Err(CogxError::invalid_argument(format!(
                    "import directory contains reserved {RESERVED_API_SEGMENT} entry: {relative}"
                ))
                .into());
            }
            let validated = validate_relative_path(&relative)?;
            let entry_path = entry.path();
            if file_type.is_dir() {
                stack.push((entry_path, validated));
            } else if file_type.is_file() {
                let target = content_root.join(&validated);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent).map_err(|error| {
                        CogxError::internal(format!("failed to create import directory: {error}"))
                    })?;
                }
                let copied = fs::copy(&entry_path, &target).map_err(|error| {
                    CogxError::internal(format!("failed to copy import file {validated}: {error}"))
                })?;
                stats.files = stats.files.saturating_add(1);
                stats.bytes = stats.bytes.saturating_add(copied);
            }
        }
    }
    Ok(())
}

// 清理失败或回滚的暂存会话目录；删除失败不覆盖原始错误。
fn remove_session_dir(import_root: &Path, staging_id: &str) {
    if let Ok(directory) = session_dir(import_root, staging_id) {
        let _ = fs::remove_dir_all(&directory);
    }
}
