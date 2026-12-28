//! 主题模型：扫描内置、全局与工作区私有主题，解析 `meta.json` 并校验样式与说明书。
//!
//! 主题只认 `meta.json`；未声明的 CSS 与说明书文件一律忽略。主题标识固定为
//! `<source>.<theme-name>`，工作区私有主题目录只写主题名，由 Core 隐式补 `local`。

pub mod css;
pub mod meta;
pub mod preview;
pub mod readme;
pub mod scan;
pub mod schedule;

pub use css::extract_css_rules;
pub use css::extract_css_var_references;
pub use css::extract_css_variables;
pub use css::inline_css_url_assets;
pub use css::prefix_css_var_references;
pub use css::prefix_css_variable_name;
pub use css::validate_theme_css;
pub use meta::ThemeMeta;
pub use meta::ThemeStyle;
pub use preview::ThemePreviewCache;
pub use preview::default_base_preview;
pub use readme::read_theme_readme;
pub use scan::ScannedTheme;
pub use scan::ThemeScope;
pub use scan::find_theme;
pub use scan::inspect_theme_directory;
pub use scan::scan_mount_themes;
pub use scan::scan_themes;
pub use scan::validate_theme_id;
pub use schedule::minute_in_schedule_range;
pub use schedule::normalize_theme_schedule;
pub use schedule::parse_time_text;
pub use schedule::remove_theme_from_schedule;
pub use schedule::scheduled_theme_for_minute;
pub use schedule::validate_theme_schedule;

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
