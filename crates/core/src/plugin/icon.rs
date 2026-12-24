//! 插件图标解析：校验插件目录内的相对图标路径，返回可拼到插件域下的规范化路径。

use cogx_fs as fs;
use std::path::Path;

/// 图标文件大小上限（字节）；超过时放弃展示，回落文字图标。
pub const MAX_ICON_BYTES: u64 = 512 * 1024;

/// 解析插件目录内的图标文件，返回规范化相对路径。
///
/// 路径越界、符号链接逃逸、缺失、非图片扩展名或超过大小上限一律返回 None。
pub fn resolve_icon_path(directory: &Path, icon: &str) -> Option<String> {
    let mut relative = icon.trim();
    while let Some(rest) = relative.strip_prefix("./") {
        relative = rest;
    }
    if relative.is_empty() || crate::file::validate_relative_path(relative).is_err() {
        return None;
    }
    let canonical_dir = fs::canonicalize(directory).ok()?;
    let candidate = canonical_dir.join(relative);
    let metadata = fs::symlink_metadata(&candidate).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_ICON_BYTES {
        return None;
    }
    let canonical_file = fs::canonicalize(&candidate).ok()?;
    if !canonical_file.starts_with(&canonical_dir) {
        return None;
    }
    if !is_supported_image(relative) {
        return None;
    }
    Some(relative.to_string())
}

// 仅接受常见图片扩展名；其他文件不当作图标展示。
fn is_supported_image(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".webp")
        || lower.ends_with(".gif")
        || lower.ends_with(".svg")
        || lower.ends_with(".ico")
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::resolve_icon_path;
    use crate::test_support::create_temp_root;
    use cogx_fs as fs;

    // 覆盖：目录内合法图标返回规范化路径；越界、缺失与不支持扩展名返回 None。
    #[test]
    fn resolves_icon_within_directory() -> anyhow::Result<()> {
        let root = create_temp_root("plugin-icon")?;
        fs::write(root.join("icon.png"), [137u8, 80, 78, 71])?;
        assert_eq!(
            resolve_icon_path(&root, "./icon.png").as_deref(),
            Some("icon.png")
        );
        assert!(resolve_icon_path(&root, "../icon.png").is_none());
        assert!(resolve_icon_path(&root, "missing.png").is_none());
        assert!(resolve_icon_path(&root, "icon.txt").is_none());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
