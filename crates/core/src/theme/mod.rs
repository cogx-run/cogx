//! 主题模型：扫描内置、全局与工作区私有主题，解析 `meta.json` 并校验样式与说明书。
//!
//! 主题只认 `meta.json`；未声明的 CSS 与 readme 文件一律忽略。主题标识固定为
//! `<source>.<theme-name>`，工作区私有主题目录只写主题名，由 Core 隐式补 `local`。

pub mod css;
pub mod meta;
pub mod readme;
pub mod scan;

pub use css::inline_css_url_assets;
pub use css::validate_theme_css;
pub use meta::ThemeMeta;
pub use meta::ThemeStyle;
pub use readme::read_theme_readme;
pub use scan::ScannedTheme;
pub use scan::ThemeScope;
pub use scan::find_theme;
pub use scan::scan_themes;
pub use scan::validate_theme_id;
