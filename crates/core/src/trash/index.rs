//! 回收站索引：`index.json` 条目定义、加载校验与原子落盘。
//!
//! 加载时校验 `trash_name` 与 `original_path` 并丢弃非法条目，防止手改索引造成路径越界。

use std::path::Path;

use serde::Deserialize;
use serde::Serialize;

use crate::error::CogxError;
use crate::file::load_json_array_file;
use crate::file::validate_relative_path;
use crate::file::write_json_atomic;

/// 回收站索引文件名。
pub(super) const TRASH_INDEX_FILE: &str = "index.json";

/// 回收站索引条目：文件本体名、原相对路径与删除时间。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct TrashRecord {
    /// `.cogx/trash/` 下的实际文件名（目录同样作为一个条目）。
    pub(super) trash_name: String,
    /// 删除前相对工作区根的 `/` 分隔路径。
    pub(super) original_path: String,
    /// 删除时间（Unix 毫秒）。
    pub(super) deleted_at: i64,
}

/// 校验回收站条目名：必须是纯文件名，禁止分隔符、越界段与隐藏名。
pub(super) fn validate_trash_name(name: &str) -> anyhow::Result<()> {
    if name.is_empty() || name == "." || name == ".." {
        return Err(CogxError::invalid_argument("invalid trash name").into());
    }
    if name.contains('/') || name.contains('\\') || name.contains('\0') || name.starts_with('.') {
        return Err(CogxError::invalid_argument("invalid trash name").into());
    }
    Ok(())
}

/// 从磁盘加载回收站索引；缺失按空列表，损坏按空列表并给警告，非法条目丢弃。
///
/// 校验内容：`trash_name` 必须是纯文件名、`original_path` 必须是合法相对路径；
/// 同一 `trash_name` 只保留第一条，避免重复条目互相覆盖。
pub(super) fn load_records(path: &Path) -> (Vec<TrashRecord>, Option<String>) {
    let (raw_records, mut warning) = load_json_array_file::<TrashRecord>(path, "trash index");
    let mut records: Vec<TrashRecord> = Vec::new();
    let mut dropped: usize = 0;
    for record in raw_records {
        if validate_trash_name(&record.trash_name).is_err() {
            dropped += 1;
            continue;
        }
        if validate_relative_path(&record.original_path).is_err() {
            dropped += 1;
            continue;
        }
        if records
            .iter()
            .any(|item| item.trash_name == record.trash_name)
        {
            dropped += 1;
            continue;
        }
        records.push(record);
    }
    if dropped > 0 {
        warning = Some(format!(
            "dropped {dropped} invalid trash record(s) from {}",
            path.display()
        ));
    }
    (records, warning)
}

/// 原子写回回收站索引（pretty + 末尾换行）。
pub(super) fn persist_records(path: &Path, records: &[TrashRecord]) -> anyhow::Result<()> {
    write_json_atomic(path, &records)
}
