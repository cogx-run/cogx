// CSS 资源地址重写：把本地 url(...) 改为资源占位并返回引用的资源路径。

use crate::error::CogxError;
use crate::text::find_ascii_case_insensitive;

use super::ASSET_PLACEHOLDER_PREFIX;
use super::Reference;
use super::classify_reference;
use super::resolve_reference;

/// 改写 CSS 文本里的本地 `url(...)` 为资源占位，并返回引用的资源路径。
///
/// 思路：按字节扫描 `url(` 跳过标识符内的伪匹配，解析可选引号与闭合括号；仅本地引用改写并收集路径。
pub(super) fn rewrite_css_urls(css: &str, base_dir: &str) -> anyhow::Result<(String, Vec<String>)> {
    let bytes = css.as_bytes();
    let mut output: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut asset_paths: Vec<String> = Vec::new();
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
        output.extend_from_slice(&bytes[cursor..found + 4]);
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
                return Err(CogxError::invalid_argument("css url string is not terminated").into());
            }
            value_end = index;
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index >= bytes.len() || bytes[index] != b')' {
                return Err(CogxError::invalid_argument("css url is not closed").into());
            }
            after_value = index + 1;
        } else {
            while index < bytes.len() && bytes[index] != b')' {
                index += 1;
            }
            if index >= bytes.len() {
                return Err(CogxError::invalid_argument("css url is not closed").into());
            }
            value_end = index;
            after_value = index + 1;
        }
        let value = String::from_utf8_lossy(&bytes[value_start..value_end])
            .trim()
            .to_string();
        match classify_reference(&value) {
            Reference::Local(raw) => {
                let path = resolve_reference(base_dir, &raw)?;
                if !asset_paths.contains(&path) {
                    asset_paths.push(path.clone());
                }
                output.push(b'"');
                output.extend_from_slice(ASSET_PLACEHOLDER_PREFIX.as_bytes());
                output.extend_from_slice(path.as_bytes());
                output.push(b'"');
                output.push(b')');
            }
            Reference::External => {
                output.extend_from_slice(&bytes[found + 4..after_value]);
            }
        }
        cursor = after_value;
    }
    output.extend_from_slice(&bytes[cursor..]);
    let rewritten = String::from_utf8(output)
        .map_err(|error| CogxError::internal(format!("css output is not utf-8: {error}")))?;
    Ok((rewritten, asset_paths))
}
