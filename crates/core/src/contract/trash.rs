use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 回收站列表视图：分页条目、全量占用与提醒阈值。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TrashListView {
    /// 当前页的回收站条目列表（按删除时间倒序）。
    pub entries: Vec<TrashEntryView>,
    /// 全部回收站条目占用字节数合计。
    pub total_bytes: u64,
    /// 提醒阈值（字节）；超过时前端提示用户清理。
    pub warn_bytes: u64,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 回收站条目总数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// 回收站条目视图：索引字段加上从磁盘实时读取的类型与体积。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TrashEntryView {
    /// `.cogx/trash/` 下的实际文件名（或目录名）。
    pub trash_name: String,
    /// 删除前相对工作区根目录的 `/` 分隔路径。
    pub original_path: String,
    /// 删除时间（Unix 毫秒）。
    pub deleted_at: i64,
    /// 条目本体是否为目录。
    pub is_directory: bool,
    /// 占用字节数；目录递归累计。
    pub size_bytes: u64,
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::TrashEntryView;

    // 覆盖：回收站视图 JSON 字段名与契约一致，类型正确。
    #[test]
    fn trash_entry_serializes_expected_fields() -> anyhow::Result<()> {
        let view = TrashEntryView {
            trash_name: "1772345678-1_todo.md".to_string(),
            original_path: "notes/todo.md".to_string(),
            deleted_at: 1_772_345_678_000,
            is_directory: false,
            size_bytes: 12,
        };
        let value = serde_json::to_value(&view)?;
        assert_eq!(value["trash_name"], "1772345678-1_todo.md");
        assert_eq!(value["original_path"], "notes/todo.md");
        assert_eq!(value["deleted_at"], 1_772_345_678_000i64);
        assert_eq!(value["is_directory"], false);
        assert_eq!(value["size_bytes"], 12);
        let parsed: TrashEntryView = serde_json::from_value(value)?;
        assert_eq!(parsed, view);
        Ok(())
    }
}
