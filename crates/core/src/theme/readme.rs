//! 主题说明书读取：按 `meta.json` 声明的路径读取 `.md` 或 `.html`，HTML 去除脚本后返回。

use std::path::Path;

use cogx_fs as fs;

use crate::contract::PluginReadme;
use crate::text::find_ascii_case_insensitive;

use super::meta::ThemeMeta;

/// 读取主题说明书；未声明或读取失败返回 None。
pub fn read_theme_readme(theme_dir: &Path, meta: &ThemeMeta) -> Option<PluginReadme> {
    let relative = meta.readme.as_deref()?;
    let normalized = relative.strip_prefix("./").unwrap_or(relative);
    let path = theme_dir.join(normalized);
    let bytes = fs::read(&path).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if normalized.to_ascii_lowercase().ends_with(".html") {
        return Some(PluginReadme::Html {
            content: sanitize_readme_html(&text),
        });
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(PluginReadme::Markdown {
        content: trimmed.to_string(),
    })
}

// 去除 script 标签与内联事件属性，保证说明书 HTML 不执行任何脚本。
fn sanitize_readme_html(html: &str) -> String {
    let mut output = html.to_string();
    loop {
        let lower = output.to_ascii_lowercase();
        let Some(start) = find_ascii_case_insensitive(lower.as_bytes(), b"<script", 0) else {
            break;
        };
        let Some(open_end) = output[start..].find('>').map(|offset| start + offset + 1) else {
            break;
        };
        let close = find_ascii_case_insensitive(lower.as_bytes(), b"</script", open_end);
        let end = match close {
            Some(index) => output[index..]
                .find('>')
                .map(|offset| index + offset + 1)
                .unwrap_or(output.len()),
            None => output.len(),
        };
        output.replace_range(start..end, "");
    }
    remove_event_attributes(&output)
}

// 移除形如 ` onclick="..."` 的内联事件属性；简单扫描开始标签内的属性文本。
fn remove_event_attributes(html: &str) -> String {
    let bytes = html.as_bytes();
    let mut output = String::with_capacity(html.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'<' {
            output.push(bytes[index] as char);
            index += 1;
            continue;
        }
        let tag_end = match html[index..].find('>') {
            Some(offset) => index + offset + 1,
            None => {
                output.push_str(&html[index..]);
                break;
            }
        };
        let tag = &html[index..tag_end];
        output.push_str(&strip_tag_events(tag));
        index = tag_end;
    }
    output
}

// 去掉单个标签里的 on* 属性，保留其余内容。
fn strip_tag_events(tag: &str) -> String {
    let lower = tag.to_ascii_lowercase();
    let mut output = String::with_capacity(tag.len());
    let mut cursor = 0usize;
    let bytes = lower.as_bytes();
    while cursor < bytes.len() {
        let Some(offset) = lower[cursor..].find(" on") else {
            output.push_str(&tag[cursor..]);
            break;
        };
        let start = cursor + offset;
        if start > 0 {
            output.push_str(&tag[cursor..start]);
        }
        let mut name_end = start + 1;
        while name_end < bytes.len()
            && (bytes[name_end].is_ascii_alphanumeric()
                || bytes[name_end] == b'-'
                || bytes[name_end] == b'_')
        {
            name_end += 1;
        }
        let mut value_end = name_end;
        while value_end < bytes.len() && bytes[value_end].is_ascii_whitespace() {
            value_end += 1;
        }
        if value_end < bytes.len() && bytes[value_end] == b'=' {
            value_end += 1;
            while value_end < bytes.len() && bytes[value_end].is_ascii_whitespace() {
                value_end += 1;
            }
            if value_end < bytes.len() && (bytes[value_end] == b'"' || bytes[value_end] == b'\'') {
                let mark = bytes[value_end];
                value_end += 1;
                while value_end < bytes.len() && bytes[value_end] != mark {
                    value_end += 1;
                }
                if value_end < bytes.len() {
                    value_end += 1;
                }
            } else {
                while value_end < bytes.len()
                    && !bytes[value_end].is_ascii_whitespace()
                    && bytes[value_end] != b'>'
                {
                    value_end += 1;
                }
            }
        }
        cursor = value_end;
    }
    output
}
