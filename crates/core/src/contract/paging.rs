//! 列表分页与排序的公共契约：分页默认值、排序方向与统一的分页切片助手。
//!
//! 宿主各 `*.list` 接口共用同一套分页语义：`page` 从 1 开始，`page_size` 默认 30、最大 200，
//! 前端按自己的页面节奏决定每页条数，Rust 统一完成筛选、排序与分页切片。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

/// 未指定每页条数时的默认分页大小。
pub const DEFAULT_PAGE_SIZE: u64 = 30;
/// 单页允许的最大条数，防止一次请求拉取过多数据。
pub const MAX_PAGE_SIZE: u64 = 200;

/// 排序方向：升序或降序。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum SortOrder {
    /// 升序。
    Asc,
    /// 降序。
    Desc,
}

/// 解析后的分页窗口：页码、每页条数与切片边界。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageWindow {
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 起始偏移条数。
    pub offset: usize,
    /// 本页最多返回条数。
    pub limit: usize,
}

/// 把可选的 `page` / `page_size` 归一化为分页窗口。
pub fn resolve_page(page: Option<u64>, page_size: Option<u64>) -> PageWindow {
    let page = page.unwrap_or(1).max(1);
    let page_size = page_size
        .unwrap_or(DEFAULT_PAGE_SIZE)
        .clamp(1, MAX_PAGE_SIZE);
    let offset = (page - 1).saturating_mul(page_size);
    let offset_usize = usize::try_from(offset).unwrap_or(usize::MAX);
    let limit = usize::try_from(page_size).unwrap_or(usize::MAX);
    PageWindow {
        page,
        page_size,
        offset: offset_usize,
        limit,
    }
}

/// 对已筛选排序的完整列表做分页切片，返回当前页、总数与是否还有下一页。
pub fn paginate<T>(items: Vec<T>, window: PageWindow) -> (Vec<T>, u64, bool) {
    let total = items.len() as u64;
    let offset_u64 = window.offset as u64;
    let has_more = offset_u64.saturating_add(window.page_size) < total;
    if window.offset >= items.len() {
        return (Vec::new(), total, false);
    }
    let page_items = items
        .into_iter()
        .skip(window.offset)
        .take(window.limit)
        .collect();
    (page_items, total, has_more)
}

/// 归一化搜索关键字：去除首尾空白并转小写；空串返回 None。
pub fn normalize_search(search: Option<&str>) -> Option<String> {
    let trimmed = search?.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.to_lowercase())
}

/// 判断文本是否包含已归一化的小写关键字。
pub fn contains_search(text: &str, needle: &str) -> bool {
    text.to_lowercase().contains(needle)
}

/// 判断多个文本字段中是否任意一项命中关键字。
pub fn matches_search(fields: &[&str], needle: &str) -> bool {
    fields.iter().any(|field| contains_search(field, needle))
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::DEFAULT_PAGE_SIZE;
    use super::MAX_PAGE_SIZE;
    use super::matches_search;
    use super::normalize_search;
    use super::paginate;
    use super::resolve_page;

    // 覆盖：页码与每页条数缺省、越界与非法值都归一到合法窗口。
    #[test]
    fn resolves_page_window_defaults_and_bounds() {
        let default_window = resolve_page(None, None);
        assert_eq!(default_window.page, 1);
        assert_eq!(default_window.page_size, DEFAULT_PAGE_SIZE);
        assert_eq!(default_window.offset, 0);
        let clamped = resolve_page(Some(0), Some(0));
        assert_eq!(clamped.page, 1);
        assert_eq!(clamped.page_size, 1);
        let maxed = resolve_page(Some(3), Some(9999));
        assert_eq!(maxed.page, 3);
        assert_eq!(maxed.page_size, MAX_PAGE_SIZE);
        assert_eq!(maxed.offset, 2 * MAX_PAGE_SIZE as usize);
    }

    // 覆盖：分页切片返回当前页、总数与 has_more，越界页返回空列表。
    #[test]
    fn paginates_items_and_reports_more() {
        let items: Vec<u32> = (0..65).collect();
        let (first, total, has_more) = paginate(items.clone(), resolve_page(None, None));
        assert_eq!(first.len(), 30);
        assert_eq!(total, 65);
        assert!(has_more);
        let (last, total, has_more) = paginate(items.clone(), resolve_page(Some(3), Some(30)));
        assert_eq!(last, vec![60, 61, 62, 63, 64]);
        assert_eq!(total, 65);
        assert!(!has_more);
        let (empty, _, has_more) = paginate(items, resolve_page(Some(4), Some(30)));
        assert!(empty.is_empty());
        assert!(!has_more);
    }

    // 覆盖：搜索关键字去空白、转小写，空串不生效；多字段匹配忽略大小写。
    #[test]
    fn normalizes_and_matches_search() {
        assert_eq!(normalize_search(None), None);
        assert_eq!(normalize_search(Some("   ")), None);
        assert_eq!(
            normalize_search(Some("  Notes ")),
            Some("notes".to_string())
        );
        assert!(matches_search(&["项目笔记", "Todo"], "todo"));
        assert!(!matches_search(&["项目笔记"], "todo"));
    }
}
