//! 主题 CSS 校验与资源内联：禁止 `@import`，`url()` 只允许主题包内相对路径。

use std::path::Path;

use base64::Engine;
use cogx_fs as fs;

use crate::css::CssUrlScan;
use crate::css::scan_css_urls;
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
    let scan = scan_css_urls(&without_comments);
    if let CssUrlScan::Malformed { error, .. } = &scan {
        return Err(CogxError::invalid_argument(format!("theme css {}", error.message())).into());
    }
    for item in scan.matches() {
        validate_css_url(&item.value)?;
    }
    Ok(())
}

/// 从主题 CSS 中提取自定义属性声明，保持出现顺序；供 Shadow DOM 导航栏复用主题色。
pub fn extract_css_variables(css: &str) -> Vec<(String, String)> {
    let without_comments = strip_css_comments(css);
    let bytes = without_comments.as_bytes();
    let mut variables: Vec<(String, String)> = Vec::new();
    let mut index = 0usize;
    while index + 2 < bytes.len() {
        if bytes[index] == b'-' && bytes[index + 1] == b'-' {
            let start = index;
            let mut cursor = index + 2;
            while cursor < bytes.len()
                && (bytes[cursor].is_ascii_alphanumeric()
                    || bytes[cursor] == b'-'
                    || bytes[cursor] == b'_')
            {
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b':' {
                let name = &without_comments[start..cursor];
                let value_start = cursor + 1;
                let mut value_end = value_start;
                while value_end < bytes.len()
                    && bytes[value_end] != b';'
                    && bytes[value_end] != b'}'
                {
                    value_end += 1;
                }
                let value = without_comments[value_start..value_end].trim();
                if !value.is_empty() {
                    variables.push((name.to_string(), value.to_string()));
                }
                index = value_end;
                continue;
            }
        }
        index += 1;
    }
    variables
}

/// 从基础 CSS 中按选择器筛选规则，并去掉外层 `@layer` 包裹；用于给 Weblet 拆分 reset 与公开工具类。
pub fn extract_css_rules(css: &str, predicate: fn(&str) -> bool) -> String {
    let without_comments = strip_css_comments(css);
    let mut body = without_comments.trim();
    if let Some(open) = body.find('{') {
        let prefix = body[..open].trim();
        if prefix.starts_with("@layer") && body.ends_with('}') {
            body = &body[open + 1..body.len() - 1];
        }
    }
    let bytes = body.as_bytes();
    let mut output = String::new();
    let mut index = 0usize;
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let selector_start = index;
        while index < bytes.len() && bytes[index] != b'{' && bytes[index] != b'}' {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        if bytes[index] == b'}' {
            index += 1;
            continue;
        }
        let selector = body[selector_start..index].trim();
        let declaration_start = index + 1;
        let mut depth = 1usize;
        index = declaration_start;
        while index < bytes.len() && depth > 0 {
            if bytes[index] == b'{' {
                depth += 1;
            } else if bytes[index] == b'}' {
                depth -= 1;
            }
            index += 1;
        }
        if depth != 0 {
            break;
        }
        if predicate(selector) {
            output.push_str(selector);
            output.push('{');
            output.push_str(&body[declaration_start..index - 1]);
            output.push('}');
        }
    }
    output
}

/// 给自定义属性名统一加前缀：已是 `--cogx-` 前缀的保持不变，其余在 `--` 后补前缀。
pub fn prefix_css_variable_name(name: &str, prefix: &str) -> String {
    if name.starts_with("--cogx-") {
        return name.to_string();
    }
    if let Some(rest) = name.strip_prefix("--") {
        return format!("{prefix}{rest}");
    }
    name.to_string()
}

/// 把 CSS 文本里的 `var(--name)` 引用改写为带前缀的变量名，保留 `var()` 的 fallback 部分；
/// 用于向第三方页面注入主题变量时避开站点自身的通用变量名。
pub fn prefix_css_var_references(css: &str, prefix: &str) -> String {
    let mut output = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("var(") {
        output.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        let Some(close) = after.find(')') else {
            output.push_str(&rest[start..]);
            return output;
        };
        let inner = &after[..close];
        let name = inner.split(',').next().unwrap_or(inner).trim();
        if name.starts_with("--") {
            let renamed = prefix_css_variable_name(name, prefix);
            output.push_str("var(");
            output.push_str(&renamed);
            if let Some(rest_inner) = inner.strip_prefix(name) {
                output.push_str(rest_inner);
            }
            output.push(')');
        } else {
            output.push_str("var(");
            output.push_str(inner);
            output.push(')');
        }
        rest = &after[close + 1..];
    }
    output.push_str(rest);
    output
}

/// 收集 CSS 文本里 `var(--name)` 引用的自定义属性名，按首次出现顺序去重。
pub fn extract_css_var_references(css: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut rest = css;
    while let Some(start) = rest.find("var(") {
        let after = &rest[start + 4..];
        let Some(close) = after.find(')') else {
            break;
        };
        let inner = &after[..close];
        let name = inner.split(',').next().unwrap_or(inner).trim();
        if name.starts_with("--") && !names.iter().any(|item| item == name) {
            names.push(name.to_string());
        }
        rest = &after[close + 1..];
    }
    names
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

/// 把 CSS 里的相对 `url()` 资源内联成 data URL；缺失、越界或语法不完整的引用保持原样。
pub fn inline_css_url_assets(theme_dir: &Path, css: &str) -> String {
    let bytes = css.as_bytes();
    let scan = scan_css_urls(css);
    let mut output: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut cursor = 0usize;
    for item in scan.matches() {
        output.extend_from_slice(&bytes[cursor..item.value_start]);
        match read_asset_data_url(theme_dir, &item.value) {
            Some(data_url) => output.extend_from_slice(data_url.as_bytes()),
            None => output.extend_from_slice(&bytes[item.value_start..item.value_end]),
        }
        output.extend_from_slice(&bytes[item.value_end..item.end]);
        cursor = item.end;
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
