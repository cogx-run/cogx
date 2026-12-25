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

use crate::contract::CspPermission;
use crate::contract::CspPermissions;
use crate::contract::NetworkPermission;
use crate::contract::PluginMeta;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::PluginPermissions;
use crate::contract::SoloMeta;
use crate::contract::WebletMeta;
use crate::contract::WorkspacePermission;
use crate::error::CogxError;
use crate::file::validate_relative_path;

mod jsonc;
mod readme;

use jsonc::normalize_jsonc;

pub use readme::parse_index_readme;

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
    let meta_text = raw.meta_json.trim().trim_start_matches('\u{feff}');
    let normalized = normalize_jsonc(meta_text);
    let meta_value = serde_json::from_str::<Value>(&normalized)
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
    let author = read_string(meta_object, "author").unwrap_or_default();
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
        author,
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

/// 把用户敲定的标题写回单个 HTML：优先更新 `#cogx-meta.title`，再更新或插入 `<title>`。
///
/// 仅处理 UTF-8 编码的插件 HTML；返回写入后的完整字节，供导入落盘时使用。
pub fn rewrite_index_title(html: &[u8], title: &str) -> anyhow::Result<Vec<u8>> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(CogxError::invalid_argument("plugin title must not be empty").into());
    }
    let mut result = String::from_utf8(html.to_vec()).map_err(|_| {
        CogxError::invalid_argument("plugin html must be valid UTF-8 to rewrite title")
    })?;
    if let Some((content_start, content_end)) = find_meta_script_content(&result) {
        let raw = result[content_start..content_end]
            .trim()
            .trim_start_matches('\u{feff}');
        let normalized = normalize_jsonc(raw);
        if let Ok(Value::Object(mut object)) = serde_json::from_str::<Value>(&normalized) {
            object.insert("title".to_string(), Value::String(trimmed.to_string()));
            let serialized = serde_json::to_string(&Value::Object(object))?;
            let escaped = serialized.replace('<', "\\u003c");
            result.replace_range(content_start..content_end, &format!("\n{escaped}\n"));
        }
    }
    let escaped_title = escape_html(trimmed);
    if let Some((tag_start, tag_end)) = find_title_tag(&result) {
        result.replace_range(
            tag_start..tag_end,
            &format!("<title>{escaped_title}</title>"),
        );
    } else if let Some(insert_at) = find_head_open_end(&result) {
        result.insert_str(insert_at, &format!("<title>{escaped_title}</title>"));
    } else {
        result.insert_str(0, &format!("<title>{escaped_title}</title>"));
    }
    Ok(result.into_bytes())
}

// 在大小写不敏感的小写副本里查找 ASCII 标签，返回原字符串中的字节下标。
fn find_tag_ci(lower: &str, needle: &str, from: usize) -> Option<usize> {
    let rest = lower.get(from..)?;
    rest.find(needle).map(|offset| from + offset)
}

// 判断开始标签是否包含指定 id 属性（支持单双引号与无引号写法）。
fn tag_has_id(tag: &str, expected: &str) -> bool {
    let bytes = tag.as_bytes();
    let mut search = 0;
    while let Some(offset) = tag[search..].find("id") {
        let index = search + offset;
        search = index + 2;
        let previous_ok = index > 0 && bytes[index - 1].is_ascii_whitespace();
        let after = tag.get(index + 2..).unwrap_or("");
        let trimmed = after.trim_start();
        let Some(value_part) = trimmed.strip_prefix('=') else {
            continue;
        };
        let value = value_part.trim_start();
        let extracted = if let Some(rest) = value.strip_prefix('"') {
            rest.split('"').next().unwrap_or("")
        } else if let Some(rest) = value.strip_prefix('\'') {
            rest.split('\'').next().unwrap_or("")
        } else {
            value
                .split(|ch: char| ch.is_ascii_whitespace() || ch == '>' || ch == '/')
                .next()
                .unwrap_or("")
        };
        if previous_ok && extracted.eq_ignore_ascii_case(expected) {
            return true;
        }
    }
    false
}

// 定位 #cogx-meta 脚本块正文区间，供写回 title 字段。
fn find_meta_script_content(text: &str) -> Option<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    let mut search = 0;
    while let Some(start) = find_tag_ci(&lower, "<script", search) {
        let after_name = start + "<script".len();
        search = after_name;
        let next_byte = lower.as_bytes().get(after_name)?;
        if !(next_byte.is_ascii_whitespace() || *next_byte == b'>' || *next_byte == b'/') {
            continue;
        }
        let open_end = find_tag_ci(&lower, ">", after_name)?;
        let tag = lower.get(start..=open_end).unwrap_or("");
        if !tag_has_id(tag, "cogx-meta") {
            search = open_end + 1;
            continue;
        }
        let content_start = open_end + 1;
        let close_start = find_tag_ci(&lower, "</script", content_start)?;
        return Some((content_start, close_start));
    }
    None
}

// 定位成对 <title> 标签的完整区间。
fn find_title_tag(text: &str) -> Option<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    let start = find_tag_ci(&lower, "<title", 0)?;
    let after_name = start + "<title".len();
    let next_byte = lower.as_bytes().get(after_name)?;
    if !(next_byte.is_ascii_whitespace() || *next_byte == b'>') {
        return None;
    }
    let open_end = find_tag_ci(&lower, ">", after_name)?;
    let close_start = find_tag_ci(&lower, "</title", open_end + 1)?;
    let close_end = find_tag_ci(&lower, ">", close_start)?;
    Some((start, close_end + 1))
}

// 定位 <head> 开始标签结束位置，用于没有 <title> 时插入标题标签。
fn find_head_open_end(text: &str) -> Option<usize> {
    let lower = text.to_ascii_lowercase();
    let start = find_tag_ci(&lower, "<head", 0)?;
    let after_name = start + "<head".len();
    let next_byte = lower.as_bytes().get(after_name)?;
    if !(next_byte.is_ascii_whitespace() || *next_byte == b'>') {
        return None;
    }
    let open_end = find_tag_ci(&lower, ">", after_name)?;
    Some(open_end + 1)
}

// 转义会破坏 <title> 标签结构的尖括号，其余字符按原文保留。
fn escape_html(text: &str) -> String {
    let mut output = String::new();
    for ch in text.chars() {
        match ch {
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            _ => output.push(ch),
        }
    }
    output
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
                .and_then(crate::validation::normalize_network_host)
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
    if let Some(csp) = object.get("csp").and_then(|value| value.as_object())
        && let Some(entry) = csp.get("static").and_then(|value| value.as_object())
    {
        let reason = entry
            .get("reason")
            .and_then(|value| value.as_str())
            .and_then(non_empty);
        permissions.csp = CspPermissions {
            static_assets: Some(CspPermission { reason }),
        };
    }
    permissions
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
