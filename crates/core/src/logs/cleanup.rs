//! 日志清理：按筛选条件逐条删除匹配日志，未匹配行与损坏行原样保留。

use std::io::ErrorKind;
use std::path::Path;

use serde_json::Value;

use crate::contract::LogCleanupResult;
use crate::error::CogxError;
use cogx_fs as fs;

use super::LogFilter;
use super::reader::collect_log_files;
use super::reader::matches_filter;
use super::reader::record_to_entry;
use super::reader::validate_optional_date;

/// 按筛选条件逐条清理日志：匹配行删除，未匹配行与损坏行原样保留。
///
/// 返回清理条数、整文件删除数与释放字节数；部分命中时原文件按原顺序写回。
pub fn cleanup_logs(root: &Path, filter: &LogFilter) -> anyhow::Result<LogCleanupResult> {
    validate_optional_date(filter.from_date.as_deref())?;
    validate_optional_date(filter.to_date.as_deref())?;
    if let (Some(from), Some(to)) = (&filter.from_date, &filter.to_date)
        && from > to
    {
        return Err(CogxError::invalid_argument("log cleanup from_date is after to_date").into());
    }
    let files = collect_log_files(root, filter.log_type)?;
    let mut deleted_entries: u64 = 0;
    let mut deleted_files: u64 = 0;
    let mut freed_bytes: u64 = 0;
    for file in &files {
        let text = match fs::read_to_string(&file.path) {
            Ok(value) => value,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(CogxError::internal(format!(
                    "failed to read log file {}: {error}",
                    file.path.display()
                ))
                .into());
            }
        };
        let original_bytes = text.len() as u64;
        let mut kept: Vec<&str> = Vec::new();
        let mut removed_here: u64 = 0;
        for line in text.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let keep = match serde_json::from_str::<Value>(line) {
                Ok(record) => match record_to_entry(&record, file.kind) {
                    Some(entry) => !matches_filter(&entry, filter),
                    None => true,
                },
                Err(_) => true,
            };
            if keep {
                kept.push(line);
            } else {
                removed_here = removed_here.saturating_add(1);
            }
        }
        if removed_here == 0 {
            continue;
        }
        deleted_entries = deleted_entries.saturating_add(removed_here);
        if kept.is_empty() {
            match fs::remove_file(&file.path) {
                Ok(()) => {
                    deleted_files = deleted_files.saturating_add(1);
                    freed_bytes = freed_bytes.saturating_add(original_bytes);
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(CogxError::internal(format!(
                        "failed to remove log file {}: {error}",
                        file.path.display()
                    ))
                    .into());
                }
            }
            continue;
        }
        let mut rewritten = kept.join("\n");
        rewritten.push('\n');
        let new_bytes = rewritten.len() as u64;
        fs::write(&file.path, rewritten.as_bytes()).map_err(|error| {
            CogxError::internal(format!(
                "failed to rewrite log file {}: {error}",
                file.path.display()
            ))
        })?;
        freed_bytes = freed_bytes.saturating_add(original_bytes.saturating_sub(new_bytes));
    }
    Ok(LogCleanupResult {
        deleted_entries,
        deleted_files,
        freed_bytes,
    })
}
