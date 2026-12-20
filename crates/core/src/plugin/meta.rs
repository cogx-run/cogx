use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use lol_html::ElementContentHandlers;
use lol_html::HtmlRewriter;
use lol_html::Selector;
use lol_html::Settings;
use lol_html::html_content::TextChunk;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use crate::contract::NetworkPermission;
use crate::contract::PluginMeta;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::PluginPermissions;
use crate::contract::PluginReadme;
use crate::contract::SoloMeta;
use crate::contract::WebletMeta;
use crate::contract::WorkspacePermission;
use crate::file::validate_relative_path;
use crate::text::find_ascii_case_insensitive;

/// 从 `index.html` 原始标签提取到的候选字段，供后续按优先级合并。
#[derive(Default)]
struct RawHtml {
    /// `<script id="cogx-meta">` 内的 JSON 文本。
    meta_json: String,
    title: String,
    description: String,
    version: String,
    keywords: String,
    /// 第一个图标 `<link>` 的 href 原始值。
    icon_href: Option<String>,
}

/// 解析 `plugin/` 下 `index.html` 的配置并生成合并降级后的元数据。
///
/// 解析失败、字段缺失或单字段非法都不阻断插件：逐字段降级，最终落到兜底默认值。
pub fn parse_index_meta(plugin_name: &PluginName, html: &[u8]) -> PluginMeta {
    let raw = extract_html_fields(html);
    let meta_value = serde_json::from_str::<Value>(raw.meta_json.trim())
        .ok()
        .filter(|value| value.is_object());
    let meta_object = meta_value.as_ref().and_then(|value| value.as_object());

    let title = read_string(meta_object, "title")
        .or_else(|| non_empty(&raw.title))
        .unwrap_or_else(|| plugin_name.as_str().to_string());
    let description = read_string(meta_object, "description")
        .or_else(|| non_empty(&raw.description))
        .unwrap_or_default();
    let version = read_string(meta_object, "version")
        .or_else(|| non_empty(&raw.version))
        .unwrap_or_else(|| "0.0.0".to_string());
    let keywords = read_string_list(meta_object, "keywords");
    let keywords = if keywords.is_empty() {
        split_keywords(&raw.keywords)
    } else {
        keywords
    };
    let icon = read_string(meta_object, "icon")
        .and_then(|value| sanitize_icon(&value))
        .or_else(|| raw.icon_href.and_then(|value| sanitize_icon(&value)));
    let default_mode = match read_string(meta_object, "defaultMode").as_deref() {
        Some("solo") => PluginMode::Solo,
        _ => PluginMode::Dock,
    };
    let navbar = meta_object
        .and_then(|object| object.get("navbar"))
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let solo = parse_solo(meta_object.and_then(|object| object.get("solo")));
    let weblet = parse_weblet(meta_object.and_then(|object| object.get("weblet")));
    let permissions = parse_permissions(meta_object.and_then(|object| object.get("permissions")));
    let config = meta_object
        .and_then(|object| object.get("config"))
        .filter(|value| value.is_object())
        .cloned()
        .unwrap_or_else(|| json!({}));

    PluginMeta {
        title,
        description,
        version,
        keywords,
        icon,
        default_mode,
        navbar,
        solo,
        weblet,
        permissions,
        config,
    }
}

// 用流式 HTML 重写器提取标题、meta、图标与 cogx-meta 文本；忽略脚本正文里的伪标签。
fn extract_html_fields(html: &[u8]) -> RawHtml {
    let raw = Rc::new(RefCell::new(RawHtml::default()));
    let result = (|| -> anyhow::Result<()> {
        let meta_selector: Selector = "script#cogx-meta".parse()?;
        let title_selector: Selector = "title".parse()?;
        let meta_tag_selector: Selector = "meta".parse()?;
        let link_selector: Selector = "link".parse()?;

        let meta_text = Rc::clone(&raw);
        let meta_handlers = ElementContentHandlers::default().text(move |chunk: &mut TextChunk| {
            meta_text.borrow_mut().meta_json.push_str(chunk.as_str());
            Ok(())
        });

        let title_text = Rc::clone(&raw);
        let title_handlers =
            ElementContentHandlers::default().text(move |chunk: &mut TextChunk| {
                title_text.borrow_mut().title.push_str(chunk.as_str());
                Ok(())
            });

        let tag_raw = Rc::clone(&raw);
        let tag_handlers = ElementContentHandlers::default().element(
            move |element: &mut lol_html::html_content::Element| {
                let name = match element.get_attribute("name") {
                    Some(value) => value.to_ascii_lowercase(),
                    None => return Ok(()),
                };
                let Some(content) = element.get_attribute("content") else {
                    return Ok(());
                };
                let mut state = tag_raw.borrow_mut();
                match name.as_str() {
                    "description" if state.description.is_empty() => {
                        state.description = content;
                    }
                    "version" if state.version.is_empty() => {
                        state.version = content;
                    }
                    "keywords" if state.keywords.is_empty() => {
                        state.keywords = content;
                    }
                    _ => {}
                }
                Ok(())
            },
        );

        let link_raw = Rc::clone(&raw);
        let link_handlers = ElementContentHandlers::default().element(
            move |element: &mut lol_html::html_content::Element| {
                if link_raw.borrow().icon_href.is_some() {
                    return Ok(());
                }
                let rel = match element.get_attribute("rel") {
                    Some(value) => value.to_ascii_lowercase(),
                    None => return Ok(()),
                };
                let has_icon = rel.split_ascii_whitespace().any(|token| token == "icon");
                if !has_icon {
                    return Ok(());
                }
                if let Some(href) = element.get_attribute("href") {
                    link_raw.borrow_mut().icon_href = Some(href);
                }
                Ok(())
            },
        );

        let settings = Settings::new()
            .append_element_content_handler((Cow::Owned(meta_selector), meta_handlers))
            .append_element_content_handler((Cow::Owned(title_selector), title_handlers))
            .append_element_content_handler((Cow::Owned(meta_tag_selector), tag_handlers))
            .append_element_content_handler((Cow::Owned(link_selector), link_handlers));
        let mut rewriter = HtmlRewriter::new(settings, |_: &[u8]| {});
        rewriter.write(html)?;
        rewriter.end()?;
        Ok(())
    })();
    let _ = result;
    match Rc::try_unwrap(raw) {
        Ok(cell) => cell.into_inner(),
        Err(shared) => {
            let borrowed = shared.borrow();
            RawHtml {
                meta_json: borrowed.meta_json.clone(),
                title: borrowed.title.clone(),
                description: borrowed.description.clone(),
                version: borrowed.version.clone(),
                keywords: borrowed.keywords.clone(),
                icon_href: borrowed.icon_href.clone(),
            }
        }
    }
}

// 读取 JSON 对象里的非空字符串字段。
fn read_string(object: Option<&Map<String, Value>>, key: &str) -> Option<String> {
    let value = object.and_then(|object| object.get(key))?.as_str()?;
    non_empty(value)
}

// 去空白后非空才返回，统一处理空字符串与纯空白字段。
fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn read_string_list(object: Option<&Map<String, Value>>, key: &str) -> Vec<String> {
    let Some(items) = object
        .and_then(|object| object.get(key))
        .and_then(|value| value.as_array())
    else {
        return Vec::new();
    };
    let mut output = Vec::new();
    for item in items {
        let Some(text) = item.as_str() else {
            continue;
        };
        let Some(value) = non_empty(text) else {
            continue;
        };
        output.push(value);
    }
    output
}

// 按逗号拆分 keywords 并去掉空项。
fn split_keywords(raw: &str) -> Vec<String> {
    let mut output = Vec::new();
    for part in raw.split(',') {
        let Some(value) = non_empty(part) else {
            continue;
        };
        output.push(value);
    }
    output
}

/// 图标只收插件目录内相对路径；外部地址、绝对路径与越界路径一律忽略。
fn sanitize_icon(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains("://")
        || trimmed.starts_with('/')
        || trimmed.starts_with('\\')
    {
        return None;
    }
    let mut normalized = trimmed;
    while let Some(rest) = normalized.strip_prefix("./") {
        normalized = rest;
    }
    if validate_relative_path(normalized).is_err() {
        return None;
    }
    Some(trimmed.to_string())
}

// 解析 solo 预设：0 或非数字回退默认值，宽高最终按最小尺寸抬升。
fn parse_solo(value: Option<&Value>) -> SoloMeta {
    let mut solo = SoloMeta::default();
    let Some(object) = value.and_then(|value| value.as_object()) else {
        return solo;
    };
    if let Some(width) = read_u32(object, "width", solo.width) {
        solo.width = width;
    }
    if let Some(height) = read_u32(object, "height", solo.height) {
        solo.height = height;
    }
    if let Some(min_width) = read_u32(object, "minWidth", solo.min_width) {
        solo.min_width = min_width;
    }
    if let Some(min_height) = read_u32(object, "minHeight", solo.min_height) {
        solo.min_height = min_height;
    }
    if let Some(frame) = object.get("frame").and_then(|value| value.as_bool()) {
        solo.frame = frame;
    }
    if let Some(transparent) = object.get("transparent").and_then(|value| value.as_bool()) {
        solo.transparent = transparent;
    }
    if solo.width < solo.min_width {
        solo.width = solo.min_width;
    }
    if solo.height < solo.min_height {
        solo.height = solo.min_height;
    }
    solo
}

// 读取正整数配置：缺失返回 None，0 或超出 u32 回退默认值。
fn read_u32(object: &Map<String, Value>, key: &str, fallback: u32) -> Option<u32> {
    let value = object.get(key)?.as_u64()?;
    if value == 0 {
        return Some(fallback);
    }
    Some(u32::try_from(value).unwrap_or(fallback))
}

// 解析 weblet 声明：只接受无空白的 http/https 地址，其余情况返回 None。
fn parse_weblet(value: Option<&Value>) -> Option<WebletMeta> {
    let object = value?.as_object()?;
    let url = non_empty(object.get("url")?.as_str()?)?;
    if !(url.starts_with("http://") || url.starts_with("https://"))
        || url.chars().any(|char| char.is_whitespace())
    {
        return None;
    }
    let user_agent = object
        .get("userAgent")
        .and_then(|value| value.as_str())
        .and_then(non_empty);
    let mut stay_in_window = Vec::new();
    if let Some(items) = object
        .get("stayInWindow")
        .and_then(|value| value.as_array())
    {
        for item in items {
            if let Some(text) = item.as_str().and_then(non_empty) {
                stay_in_window.push(text);
            }
        }
    }
    Some(WebletMeta {
        url,
        user_agent,
        stay_in_window,
    })
}

// 解析权限声明：逐条校验主机名与访问级别，非法条目直接丢弃。
fn parse_permissions(value: Option<&Value>) -> PluginPermissions {
    let mut permissions = PluginPermissions::default();
    let Some(object) = value.and_then(|value| value.as_object()) else {
        return permissions;
    };
    if let Some(items) = object.get("network").and_then(|value| value.as_array()) {
        for item in items {
            let Some(entry) = item.as_object() else {
                continue;
            };
            let Some(host) = entry
                .get("host")
                .and_then(|value| value.as_str())
                .map(|value| value.trim().to_ascii_lowercase())
                .filter(|value| is_valid_host(value))
            else {
                continue;
            };
            let reason = entry
                .get("reason")
                .and_then(|value| value.as_str())
                .and_then(non_empty);
            permissions.network.push(NetworkPermission { host, reason });
        }
    }
    if let Some(items) = object.get("workspace").and_then(|value| value.as_array()) {
        for item in items {
            let Some(entry) = item.as_object() else {
                continue;
            };
            let Some(access) = entry
                .get("access")
                .and_then(|value| value.as_str())
                .map(str::trim)
                .filter(|value| *value == "read" || *value == "write")
            else {
                continue;
            };
            let reason = entry
                .get("reason")
                .and_then(|value| value.as_str())
                .and_then(non_empty);
            permissions.workspace.push(WorkspacePermission {
                access: access.to_string(),
                reason,
            });
        }
    }
    permissions
}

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

// 主机名白名单校验：只允许小写字母、数字、点和连字符，禁止首尾点与连续点。
fn is_valid_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    let allowed = host.bytes().all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'.' || byte == b'-'
    });
    if !allowed {
        return false;
    }
    !host.starts_with('.') && !host.ends_with('.') && !host.contains("..")
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
