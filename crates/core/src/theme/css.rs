//! 主题 CSS 校验与资源内联：禁止 `@import`，`url()` 只允许主题包内相对路径。

use std::path::Path;

use base64::Engine;
use cogx_fs as fs;

use crate::error::CogxError;
use crate::file::resolve_within_root;
use crate::file::validate_relative_path;
use crate::text::find_ascii_case_insensitive;

/// 校验主题 CSS 文本：去掉注释后拒绝 `@import`，并逐个校验 `url()` 引用的相对路径。
pub fn validate_theme_css(css: &str) -> anyhow::Result<()> {
    let without_comments = strip_css_comments(css);
    let bytes = without_comments.as_bytes();
    if find_ascii_case_insensitive(bytes, b"@import", 0).is_some() {
        return Err(CogxError::invalid_argument("theme css must not use @import").into());
    }
    let mut cursor = 0usize;
    while let Some(found) = find_ascii_case_insensitive(bytes, b"url(", cursor) {
        if found > 0 {
            let previous = bytes[found - 1];
            if previous.is_ascii_alphanumeric() || previous == b'-' || previous == b'_' {
                cursor = found + 4;
                continue;
            }
        }
        let mut index = found + 4;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let quote = if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
            let mark = bytes[index];
            index += 1;
            Some(mark)
        } else {
            None
        };
        let value_start = index;
        let value_end;
        let after_value;
        if let Some(mark) = quote {
            while index < bytes.len() && bytes[index] != mark {
                index += 1;
            }
            if index >= bytes.len() {
                return Err(
                    CogxError::invalid_argument("theme css url string is not terminated").into(),
                );
            }
            value_end = index;
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index >= bytes.len() || bytes[index] != b')' {
                return Err(CogxError::invalid_argument("theme css url is not closed").into());
            }
            after_value = index + 1;
        } else {
            while index < bytes.len() && bytes[index] != b')' {
                index += 1;
            }
            if index >= bytes.len() {
                return Err(CogxError::invalid_argument("theme css url is not closed").into());
            }
            value_end = index;
            after_value = index + 1;
        }
        let value = String::from_utf8_lossy(&bytes[value_start..value_end])
            .trim()
            .to_string();
        validate_css_url(&value)?;
        cursor = after_value;
    }
    Ok(())
}

/// 校验单个 `url()` 引用：只允许 `./filename` 或 `filename` 形式的包内相对路径。
pub fn validate_css_url(value: &str) -> anyhow::Result<()> {
    if value.is_empty() {
        return Err(CogxError::invalid_argument("theme css url must not be empty").into());
    }
    if value.starts_with('/')
        || value.starts_with('\\')
        || value.contains(':')
        || value.contains('\\')
        || value.contains('?')
        || value.contains('#')
        || value.contains('\0')
    {
        return Err(CogxError::invalid_argument(format!(
            "theme css url must be relative: {value}"
        ))
        .into());
    }
    let without_dot = value.strip_prefix("./").unwrap_or(value);
    if without_dot.is_empty() || without_dot == "." || without_dot == ".." {
        return Err(
            CogxError::invalid_argument(format!("theme css url is invalid: {value}")).into(),
        );
    }
    for segment in without_dot.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." || segment.starts_with('.') {
            return Err(CogxError::invalid_argument(format!(
                "theme css url contains invalid segment: {value}"
            ))
            .into());
        }
    }
    validate_relative_path(without_dot)?;
    Ok(())
}

/// 把 CSS 里的相对 `url()` 资源内联成 data URL；缺失或越界的引用保持原样。
pub fn inline_css_url_assets(theme_dir: &Path, css: &str) -> String {
    let bytes = css.as_bytes();
    let mut output: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut cursor = 0usize;
    while let Some(found) = find_ascii_case_insensitive(bytes, b"url(", cursor) {
        if found > 0 {
            let previous = bytes[found - 1];
            if previous.is_ascii_alphanumeric() || previous == b'-' || previous == b'_' {
                output.extend_from_slice(&bytes[cursor..found + 4]);
                cursor = found + 4;
                continue;
            }
        }
        let mut index = found + 4;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let quote = if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
            let mark = bytes[index];
            index += 1;
            Some(mark)
        } else {
            None
        };
        let value_start = index;
        let value_end;
        let after_value;
        if let Some(mark) = quote {
            while index < bytes.len() && bytes[index] != mark {
                index += 1;
            }
            if index >= bytes.len() {
                output.extend_from_slice(&bytes[cursor..]);
                return String::from_utf8_lossy(&output).into_owned();
            }
            value_end = index;
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index >= bytes.len() || bytes[index] != b')' {
                output.extend_from_slice(&bytes[cursor..]);
                return String::from_utf8_lossy(&output).into_owned();
            }
            after_value = index + 1;
        } else {
            while index < bytes.len() && bytes[index] != b')' {
                index += 1;
            }
            if index >= bytes.len() {
                output.extend_from_slice(&bytes[cursor..]);
                return String::from_utf8_lossy(&output).into_owned();
            }
            value_end = index;
            after_value = index + 1;
        }
        let value = String::from_utf8_lossy(&bytes[value_start..value_end])
            .trim()
            .to_string();
        output.extend_from_slice(&bytes[cursor..value_start]);
        match read_asset_data_url(theme_dir, &value) {
            Some(data_url) => output.extend_from_slice(data_url.as_bytes()),
            None => output.extend_from_slice(&bytes[value_start..value_end]),
        }
        output.extend_from_slice(&bytes[value_end..after_value]);
        cursor = after_value;
    }
    output.extend_from_slice(&bytes[cursor..]);
    String::from_utf8_lossy(&output).into_owned()
}

// 读取主题包内资源并转成 data URL；只接受包内相对路径。
fn read_asset_data_url(theme_dir: &Path, value: &str) -> Option<String> {
    if validate_css_url(value).is_err() {
        return None;
    }
    let relative = value.strip_prefix("./").unwrap_or(value);
    let resolved = resolve_within_root(theme_dir, relative).ok()?;
    let metadata = fs::symlink_metadata(&resolved).ok()?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return None;
    }
    let bytes = fs::read(&resolved).ok()?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!(
        "data:{};base64,{encoded}",
        mime_type_for_path(relative)
    ))
}

// 按扩展名推断资源 MIME 类型。
fn mime_type_for_path(path: &str) -> &'static str {
    let extension = match path.rsplit_once('.') {
        Some((_, value)) => value.to_ascii_lowercase(),
        None => return "application/octet-stream",
    };
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    }
}

// 去掉 CSS 注释，保留其余文本，避免注释里的 @import/url 误判。
fn strip_css_comments(css: &str) -> String {
    let bytes = css.as_bytes();
    let mut output: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if index + 1 < bytes.len() && bytes[index] == b'/' && bytes[index + 1] == b'*' {
            index += 2;
            while index + 1 < bytes.len() && !(bytes[index] == b'*' && bytes[index + 1] == b'/') {
                index += 1;
            }
            if index + 1 < bytes.len() {
                index += 2;
            } else {
                index = bytes.len();
            }
            continue;
        }
        output.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}
