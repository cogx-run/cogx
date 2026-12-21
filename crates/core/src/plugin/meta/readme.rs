use crate::contract::PluginReadme;
use crate::text::find_ascii_case_insensitive;

/// 从 `index.html` 解析 `#cogx-readme`：`<script id="cogx-readme" type="text/markdown">` 为 Markdown，
/// `<template id="cogx-readme">` 为富文本 HTML；内容去首尾空白后为空则视为未声明。
pub fn parse_index_readme(html: &[u8]) -> Option<PluginReadme> {
    let text = String::from_utf8_lossy(html);
    if let Some((attributes, content)) = find_readme_tag(&text, "script") {
        let trimmed = content.trim().to_string();
        if !trimmed.is_empty() {
            let media_type = attribute_value(&attributes, "type").unwrap_or_default();
            let normalized = media_type.trim().to_ascii_lowercase();
            if normalized == "text/html" {
                return Some(PluginReadme::Html { content: trimmed });
            }
            return Some(PluginReadme::Markdown { content: trimmed });
        }
    }
    if let Some((_attributes, content)) = find_readme_tag(&text, "template") {
        let trimmed = content.trim().to_string();
        if !trimmed.is_empty() {
            return Some(PluginReadme::Html { content: trimmed });
        }
    }
    None
}

// 在文档中查找带 id="cogx-readme" 的指定标签，返回属性文本与内部 HTML。
fn find_readme_tag(text: &str, tag: &str) -> Option<(String, String)> {
    let bytes = text.as_bytes();
    let lower = text.to_ascii_lowercase();
    let lower_bytes = lower.as_bytes();
    let open_prefix = format!("<{tag}");
    let close_prefix = format!("</{tag}");
    let open_bytes = open_prefix.as_bytes();
    let close_bytes = close_prefix.as_bytes();
    let mut cursor = 0usize;
    while let Some(index) = find_ascii_case_insensitive(lower_bytes, open_bytes, cursor) {
        let after = index + open_bytes.len();
        if after >= lower_bytes.len() {
            return None;
        }
        let next = lower_bytes[after];
        if next != b'>' && next != b'/' && !next.is_ascii_whitespace() {
            cursor = after;
            continue;
        }
        let open_end = find_tag_close(bytes, index)?;
        let attributes = text[index + open_bytes.len()..open_end - 1].to_string();
        let id = attribute_value(&attributes, "id").unwrap_or_default();
        if id.trim() != "cogx-readme" {
            cursor = open_end;
            continue;
        }
        let content_start = open_end;
        let content_end = find_ascii_case_insensitive(lower_bytes, close_bytes, content_start)?;
        return Some((attributes, text[content_start..content_end].to_string()));
    }
    None
}

// 从标签起始位置找到 `>` 之后的位置，跳过引号内的内容。
fn find_tag_close(bytes: &[u8], start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(current) = quote {
            if byte == current {
                quote = None;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if byte == b'>' {
            return Some(index + 1);
        }
        index += 1;
    }
    None
}

// 读取开始标签属性里的指定属性值，支持双引号、单引号与无引号写法。
fn attribute_value(attributes: &str, wanted: &str) -> Option<String> {
    let lower = attributes.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let name = wanted.to_ascii_lowercase();
    let name_bytes = name.as_bytes();
    let mut cursor = 0usize;
    while let Some(offset) = lower[cursor..].find(&name) {
        let start = cursor + offset;
        let before_ok = start == 0 || bytes[start - 1].is_ascii_whitespace();
        let after_name = start + name_bytes.len();
        let after_ok = after_name < bytes.len()
            && (bytes[after_name].is_ascii_whitespace() || bytes[after_name] == b'=');
        if !before_ok || !after_ok {
            cursor = after_name;
            continue;
        }
        let mut index = after_name;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] != b'=' {
            cursor = after_name;
            continue;
        }
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() {
            return None;
        }
        let quote = bytes[index];
        if quote == b'"' || quote == b'\'' {
            let value_start = index + 1;
            let value_end = lower[value_start..].find(quote as char)? + value_start;
            return Some(attributes[value_start..value_end].to_string());
        }
        let value_start = index;
        let mut value_end = value_start;
        while value_end < bytes.len()
            && !bytes[value_end].is_ascii_whitespace()
            && bytes[value_end] != b'>'
        {
            value_end += 1;
        }
        return Some(attributes[value_start..value_end].to_string());
    }
    None
}
