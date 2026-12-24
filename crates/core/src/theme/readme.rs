//! 主题说明书读取：按 `meta.json` 声明的路径读取 `.md` 或 `.html` 原样返回。
//!
//! Rust 只负责读取与拆分传送；Markdown 渲染与 HTML 清洗统一由前端完成。

use std::path::Path;

use cogx_fs as fs;

use crate::contract::PluginReadme;

use super::meta::ThemeMeta;

/// 读取主题说明书；未声明或读取失败返回 None。
pub fn read_theme_readme(theme_dir: &Path, meta: &ThemeMeta) -> Option<PluginReadme> {
    let relative = meta.readme.as_deref()?;
    let normalized = relative.strip_prefix("./").unwrap_or(relative);
    let path = theme_dir.join(normalized);
    let bytes = fs::read(&path).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if normalized.to_ascii_lowercase().ends_with(".html") {
        return Some(PluginReadme::Html { content: text });
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(PluginReadme::Markdown {
        content: trimmed.to_string(),
    })
}
