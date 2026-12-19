//! zip 安全解压：先整体校验条目路径与链接类型，再流式写入 `content/` 并回报字节进度。

use std::fs;
use std::fs::File;
use std::io::ErrorKind;
use std::io::Read;
use std::io::Write;
use std::path::Path;

use crate::error::CogxError;
use crate::file::is_hidden_name;
use crate::file::join_relative_path;
use crate::file::validate_relative_path;

/// 解压进度回调：已写入字节数与预估总字节数。
pub type ExtractProgress<'a> = &'a mut dyn FnMut(u64, u64);

/// 待解压的计划条目：校验通过后记录索引、目标相对路径与是否目录。
struct PlannedEntry {
    index: usize,
    relative: String,
    is_dir: bool,
}

// 累加未压缩总字节数，用于解压进度预估。
fn plan_entries(archive: &mut zip::ZipArchive<File>) -> anyhow::Result<(Vec<PlannedEntry>, u64)> {
    let mut plans: Vec<PlannedEntry> = Vec::new();
    let mut total_bytes: u64 = 0;
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|error| {
            CogxError::invalid_argument(format!("invalid zip entry at index {index}: {error}"))
        })?;
        let raw_name = entry.name().map_err(|error| {
            CogxError::invalid_argument(format!("invalid zip entry name at index {index}: {error}"))
        })?;
        let name = raw_name.to_string();
        // 先挡符号链接与特殊文件，再校验路径形态。
        if let Some(mode) = entry.unix_mode() {
            let file_type = mode & 0o170000;
            if file_type == 0o120000 {
                return Err(
                    CogxError::invalid_argument(format!("zip entry is a symlink: {name}")).into(),
                );
            }
            if file_type != 0 && file_type != 0o100000 && file_type != 0o040000 {
                return Err(CogxError::invalid_argument(format!(
                    "zip entry has unsupported file type: {name}"
                ))
                .into());
            }
        }
        let is_dir = entry.is_dir();
        let Some(relative) = normalize_entry_name(&name)? else {
            continue;
        };
        if !is_dir {
            total_bytes = total_bytes.saturating_add(entry.size());
        }
        plans.push(PlannedEntry {
            index,
            relative,
            is_dir,
        });
    }
    Ok((plans, total_bytes))
}

// 规范化 zip 条目路径：拒绝绝对路径与 `..`，跳过隐藏条目与 __MACOSX，其余走统一路径校验。
fn normalize_entry_name(raw: &str) -> anyhow::Result<Option<String>> {
    let replaced = raw.replace('\\', "/");
    if replaced.starts_with('/') {
        return Err(
            CogxError::invalid_argument(format!("zip entry uses an absolute path: {raw}")).into(),
        );
    }
    let trimmed = replaced.trim_end_matches('/');
    if trimmed.is_empty() {
        return Ok(None);
    }
    let mut segments: Vec<&str> = Vec::new();
    let mut hidden = false;
    for segment in trimmed.split('/') {
        if segment == ".." {
            return Err(CogxError::invalid_argument(format!(
                "zip entry escapes content root: {raw}"
            ))
            .into());
        }
        if segment.is_empty() || segment == "." {
            continue;
        }
        if is_hidden_name(segment) {
            hidden = true;
        }
        segments.push(segment);
    }
    if segments.is_empty() {
        return Ok(None);
    }
    if hidden {
        return Ok(None);
    }
    if segments[0] == "__MACOSX" {
        return Ok(None);
    }
    let joined = segments.join("/");
    let validated = validate_relative_path(&joined).map_err(|error| {
        CogxError::invalid_argument(format!("unsafe zip entry path {raw}: {error}"))
    })?;
    Ok(Some(validated))
}

// 清理旧的 content 目录并新建；目录是本次会话自己的展开区，允许覆盖重试。
fn reset_content_dir(content_dir: &Path) -> anyhow::Result<()> {
    match fs::symlink_metadata(content_dir) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(CogxError::invalid_argument(
                    "import content directory must not be a symlink",
                )
                .into());
            }
            if metadata.is_dir() {
                fs::remove_dir_all(content_dir).map_err(|error| {
                    CogxError::internal(format!(
                        "failed to clear import content directory: {error}"
                    ))
                })?;
            } else {
                fs::remove_file(content_dir).map_err(|error| {
                    CogxError::internal(format!("failed to clear import content path: {error}"))
                })?;
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to inspect import content path: {error}"
            ))
            .into());
        }
    }
    fs::create_dir_all(content_dir).map_err(|error| {
        CogxError::internal(format!(
            "failed to create import content directory: {error}"
        ))
        .into()
    })
}

/// 把 zip 包流式解压到 `content_dir`，拒绝绝对路径、`..`、符号链接与非法路径。
///
/// 先完整校验所有条目，确认无误后再动磁盘，避免非法包留下半截目录；
/// 写文件时按块读取并限频回报进度，不把整个条目读进内存。
pub fn extract_zip_safely(
    archive_path: &Path,
    content_dir: &Path,
    on_progress: ExtractProgress,
) -> anyhow::Result<()> {
    let file = File::open(archive_path).map_err(|error| {
        CogxError::internal(format!(
            "failed to open zip archive for extraction: {error}"
        ))
    })?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|error| CogxError::invalid_argument(format!("invalid zip archive: {error}")))?;
    let (plans, total_bytes) = plan_entries(&mut archive)?;
    reset_content_dir(content_dir)?;
    // 进度按总量 1% 或 64 KiB 取较大值节流，避免大文件产生海量回调。
    let threshold = (total_bytes / 100).max(64 * 1024);
    let mut done_bytes: u64 = 0;
    let mut last_reported: u64 = 0;
    for plan in &plans {
        let target = join_relative_path(content_dir, &plan.relative);
        if plan.is_dir {
            fs::create_dir_all(&target).map_err(|error| {
                CogxError::internal(format!("failed to create extracted directory: {error}"))
            })?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                CogxError::internal(format!(
                    "failed to create extracted parent directory: {error}"
                ))
            })?;
        }
        let mut entry = archive.by_index(plan.index).map_err(|error| {
            CogxError::invalid_argument(format!("failed to read zip entry: {error}"))
        })?;
        let mut output = File::create(&target).map_err(|error| {
            CogxError::internal(format!("failed to create extracted file: {error}"))
        })?;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = entry.read(&mut buffer).map_err(|error| {
                CogxError::invalid_argument(format!("failed to decompress zip entry: {error}"))
            })?;
            if read == 0 {
                break;
            }
            output.write_all(&buffer[..read]).map_err(|error| {
                CogxError::internal(format!("failed to write extracted file: {error}"))
            })?;
            done_bytes = done_bytes.saturating_add(read as u64);
            if done_bytes.saturating_sub(last_reported) >= threshold {
                last_reported = done_bytes;
                let current = done_bytes.min(total_bytes);
                on_progress(current, total_bytes);
            }
        }
    }
    on_progress(total_bytes, total_bytes);
    Ok(())
}

// ============================================================================
// 单元测试
// ============================================================================

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::extract_zip_safely;
    use super::normalize_entry_name;
    use crate::test_support::create_temp_root;
    use crate::test_support::write_zip;
    use std::fs;

    // 覆盖：正常多层级 zip 解压到 content，目录与文件内容一致。
    #[test]
    fn extracts_nested_archive_into_content_directory() -> anyhow::Result<()> {
        let root = create_temp_root("extract-ok")?;
        let archive = root.join("package.zip");
        write_zip(
            &archive,
            &[
                ("plugin/", b""),
                ("plugin/index.html", b"<html>ok</html>"),
                ("plugin/assets/app.js", b"console.log(1)"),
            ],
        )?;
        let content = root.join("content");
        let mut progress_calls = 0u32;
        let mut callback = |_current: u64, _total: u64| {
            progress_calls += 1;
        };
        extract_zip_safely(&archive, &content, &mut callback)?;
        assert_eq!(
            fs::read_to_string(content.join("plugin/index.html"))?,
            "<html>ok</html>"
        );
        assert_eq!(
            fs::read_to_string(content.join("plugin/assets/app.js"))?,
            "console.log(1)"
        );
        assert!(progress_calls >= 1);
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：绝对路径、.. 越界条目被拒绝，且不留下任何解压产物。
    #[test]
    fn rejects_absolute_and_parent_entries() -> anyhow::Result<()> {
        let root = create_temp_root("extract-unsafe")?;
        let content = root.join("content");

        let absolute = root.join("absolute.zip");
        write_zip(&absolute, &[("/etc/evil.txt", b"nope")])?;
        assert!(extract_zip_safely(&absolute, &content, &mut |_, _| {}).is_err());
        assert!(!content.exists());

        let parent = root.join("parent.zip");
        write_zip(&parent, &[("plugin/../../evil.txt", b"nope")])?;
        assert!(extract_zip_safely(&parent, &content, &mut |_, _| {}).is_err());
        assert!(!content.exists());

        let backslash = root.join("backslash.zip");
        write_zip(&backslash, &[("..\\evil.txt", b"nope")])?;
        assert!(extract_zip_safely(&backslash, &content, &mut |_, _| {}).is_err());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：跳过隐藏条目与 __MACOSX，不因系统附带文件中断导入。
    #[test]
    fn skips_hidden_and_macos_metadata_entries() -> anyhow::Result<()> {
        let root = create_temp_root("extract-skip")?;
        let archive = root.join("package.zip");
        write_zip(
            &archive,
            &[
                ("__MACOSX/._index.html", b"junk"),
                ("plugin/.DS_Store", b"junk"),
                ("plugin/index.html", b"<html></html>"),
            ],
        )?;
        let content = root.join("content");
        extract_zip_safely(&archive, &content, &mut |_, _| {})?;
        assert!(content.join("plugin/index.html").is_file());
        assert!(!content.join("__MACOSX").exists());
        assert!(!content.join("plugin/.DS_Store").exists());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：符号链接条目直接拒绝。
    #[cfg(unix)]
    #[test]
    fn rejects_symlink_entries() -> anyhow::Result<()> {
        let root = create_temp_root("extract-symlink")?;
        let archive = root.join("symlink.zip");
        let file = fs::File::create(&archive)?;
        let mut writer = zip::ZipWriter::new(file);
        let mut options: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default();
        options = options.unix_permissions(0o777);
        writer.add_symlink("plugin/link", "/etc/passwd", options)?;
        writer.finish()?;
        let content = root.join("content");
        let result = extract_zip_safely(&archive, &content, &mut |_, _| {});
        assert!(result.is_err());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：条目路径规范化跳过隐藏段、拒绝越界与绝对路径。
    #[test]
    fn normalizes_entry_names() -> anyhow::Result<()> {
        assert_eq!(
            normalize_entry_name("plugin/assets/app.js")?,
            Some("plugin/assets/app.js".to_string())
        );
        assert_eq!(normalize_entry_name("plugin/.hidden")?, None);
        assert_eq!(normalize_entry_name("__MACOSX/._a")?, None);
        assert_eq!(
            normalize_entry_name("plugin/./index.html")?,
            Some("plugin/index.html".to_string())
        );
        assert!(normalize_entry_name("../evil").is_err());
        assert!(normalize_entry_name("a/../b").is_err());
        assert!(normalize_entry_name("/abs").is_err());
        Ok(())
    }
}
