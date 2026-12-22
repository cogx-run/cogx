//! 插件图标读取：把插件目录内的相对图标文件转成 data URL，供控制中心卡片展示。

use cogx_fs as fs;
use std::path::Path;

use base64::Engine;

/// 图标文件大小上限（字节）；超过时放弃内嵌，回落文字图标。
pub const MAX_ICON_BYTES: u64 = 512 * 1024;

/// 读取插件目录内的图标并编码为 data URL；路径越界、符号链接、读失败或过大一律返回 None。
pub fn read_icon_data_url(directory: &Path, icon: &str) -> Option<String> {
    let trimmed = icon.trim();
    let relative = match trimmed.strip_prefix("./") {
        Some(value) => value,
        None => trimmed,
    };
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
    let media_type = media_type_for_path(relative)?;
    let bytes = fs::read(&canonical_file).ok()?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{media_type};base64,{encoded}"))
}

// 按扩展名推断图片 MIME；不认识的扩展名不内嵌。
fn media_type_for_path(path: &str) -> Option<&'static str> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".png") {
        return Some("image/png");
    }
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        return Some("image/jpeg");
    }
    if lower.ends_with(".webp") {
        return Some("image/webp");
    }
    if lower.ends_with(".gif") {
        return Some("image/gif");
    }
    if lower.ends_with(".svg") {
        return Some("image/svg+xml");
    }
    if lower.ends_with(".ico") {
        return Some("image/x-icon");
    }
    None
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::read_icon_data_url;
    use crate::test_support::create_temp_root;
    use cogx_fs as fs;

    // 覆盖：目录内合法图标转成 data URL；越界、缺失与不支持扩展名返回 None。
    #[test]
    fn reads_icon_within_directory() -> anyhow::Result<()> {
        let root = create_temp_root("plugin-icon")?;
        fs::write(root.join("icon.png"), [137u8, 80, 78, 71])?;
        let url = read_icon_data_url(&root, "./icon.png");
        assert_eq!(url.as_deref(), Some("data:image/png;base64,iVBORw=="));
        assert!(read_icon_data_url(&root, "../icon.png").is_none());
        assert!(read_icon_data_url(&root, "missing.png").is_none());
        assert!(read_icon_data_url(&root, "icon.txt").is_none());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
