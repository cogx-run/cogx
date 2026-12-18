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
use crate::contract::SoloMeta;
use crate::contract::WebletMeta;
use crate::contract::WorkspacePermission;
use crate::file::validate_relative_path;

#[derive(Default)]
struct RawHtml {
    meta_json: String,
    meta_seen: bool,
    title: String,
    description: String,
    version: String,
    keywords: String,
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
        .unwrap_or(true);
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

fn extract_html_fields(html: &[u8]) -> RawHtml {
    let raw = Rc::new(RefCell::new(RawHtml::default()));
    let result = (|| -> anyhow::Result<()> {
        let meta_selector: Selector = "script#cogx-meta".parse()?;
        let title_selector: Selector = "title".parse()?;
        let meta_tag_selector: Selector = "meta".parse()?;
        let link_selector: Selector = "link".parse()?;

        let meta_seen = Rc::clone(&raw);
        let meta_text = Rc::clone(&raw);
        let meta_handlers = ElementContentHandlers::default()
            .element(move |_element: &mut lol_html::html_content::Element| {
                meta_seen.borrow_mut().meta_seen = true;
                Ok(())
            })
            .text(move |chunk: &mut TextChunk| {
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
    let value = raw.borrow().meta_seen;
    let mut output = RawHtml::default();
    let borrowed = raw.borrow();
    output.meta_seen = value;
    if borrowed.meta_seen {
        output.meta_json = borrowed.meta_json.clone();
    }
    output.title = borrowed.title.clone();
    output.description = borrowed.description.clone();
    output.version = borrowed.version.clone();
    output.keywords = borrowed.keywords.clone();
    output.icon_href = borrowed.icon_href.clone();
    output
}

fn read_string(object: Option<&Map<String, Value>>, key: &str) -> Option<String> {
    let value = object.and_then(|object| object.get(key))?.as_str()?;
    non_empty(value)
}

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

fn read_u32(object: &Map<String, Value>, key: &str, fallback: u32) -> Option<u32> {
    let value = object.get(key)?.as_u64()?;
    if value == 0 {
        return Some(fallback);
    }
    Some(u32::try_from(value).unwrap_or(fallback))
}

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

#[cfg(test)]
mod tests {
    use super::parse_index_meta;
    use crate::contract::PluginMode;
    use crate::contract::PluginName;

    fn plugin_name() -> anyhow::Result<PluginName> {
        PluginName::parse("my-tool")
    }

    #[test]
    fn falls_back_to_plugin_name_and_defaults() -> anyhow::Result<()> {
        let name = plugin_name()?;
        let meta = parse_index_meta(&name, b"<html><head><title>  </title></head></html>");
        assert_eq!(meta.title, "my-tool");
        assert_eq!(meta.description, "");
        assert_eq!(meta.version, "0.0.0");
        assert!(meta.keywords.is_empty());
        assert_eq!(meta.default_mode, PluginMode::Dock);
        assert!(meta.navbar);
        assert_eq!(meta.solo.width, 360);
        assert_eq!(meta.solo.height, 480);
        assert!(meta.weblet.is_none());
        assert!(meta.permissions.network.is_empty());
        assert_eq!(meta.config, serde_json::json!({}));
        Ok(())
    }

    #[test]
    fn html_fallbacks_fill_title_description_version_keywords_icon() -> anyhow::Result<()> {
        let name = plugin_name()?;
        let html = r#"<html><head>
            <title>极简番茄钟</title>
            <meta name="description" content="专注工具">
            <meta name="version" content="1.2.3">
            <meta name="keywords" content="番茄, 专注, ">
            <link rel="shortcut icon" href="./assets/icon.png">
        </head></html>"#;
        let meta = parse_index_meta(&name, html.as_bytes());
        assert_eq!(meta.title, "极简番茄钟");
        assert_eq!(meta.description, "专注工具");
        assert_eq!(meta.version, "1.2.3");
        assert_eq!(meta.keywords, vec!["番茄", "专注"]);
        assert_eq!(meta.icon.as_deref(), Some("./assets/icon.png"));
        Ok(())
    }

    #[test]
    fn cogx_meta_overrides_html_and_drops_invalid_items() -> anyhow::Result<()> {
        let name = plugin_name()?;
        let html = r#"<html><head>
            <title>HTML 标题</title>
            <script id="cogx-meta" type="application/json">
            {
              "title": "Meta 标题",
              "description": "描述",
              "defaultMode": "solo",
              "navbar": false,
              "solo": { "width": 300, "height": 240, "minWidth": 420, "frame": true },
              "weblet": { "url": "https://example.com", "userAgent": "UA", "stayInWindow": ["example.com", 3] },
              "permissions": {
                "network": [
                  { "host": "API.Example.com", "reason": "同步" },
                  { "host": "*.bad.com" },
                  { "host": "bad.com/path" }
                ],
                "workspace": [
                  { "access": "read", "reason": "读取" },
                  { "access": "delete" }
                ]
              },
              "config": { "minutes": { "type": "number", "default": 25 } }
            }
            </script>
        </head></html>"#;
        let meta = parse_index_meta(&name, html.as_bytes());
        assert_eq!(meta.title, "Meta 标题");
        assert_eq!(meta.default_mode, PluginMode::Solo);
        assert!(!meta.navbar);
        assert_eq!(meta.solo.width, 420);
        assert_eq!(meta.solo.height, 240);
        assert!(meta.solo.frame);
        let weblet = meta.weblet.as_ref().expect("weblet meta");
        assert_eq!(weblet.url, "https://example.com");
        assert_eq!(weblet.stay_in_window, vec!["example.com"]);
        assert_eq!(meta.permissions.network.len(), 1);
        assert_eq!(meta.permissions.network[0].host, "api.example.com");
        assert_eq!(meta.permissions.workspace.len(), 1);
        assert_eq!(meta.permissions.workspace[0].access, "read");
        assert_eq!(meta.config["minutes"]["default"], 25);
        Ok(())
    }

    #[test]
    fn invalid_icon_and_broken_json_fall_back() -> anyhow::Result<()> {
        let name = plugin_name()?;
        let html = r#"<html><head>
            <title>标题</title>
            <link rel="icon" href="https://evil.example/icon.png">
            <script id="cogx-meta" type="application/json">{ broken</script>
        </head></html>"#;
        let meta = parse_index_meta(&name, html.as_bytes());
        assert_eq!(meta.title, "标题");
        assert_eq!(meta.icon, None);
        Ok(())
    }

    #[test]
    fn fake_meta_tag_inside_script_text_is_ignored() -> anyhow::Result<()> {
        let name = plugin_name()?;
        let html = r#"<html><head><title>Real</title>
            <script>var fake = '<script id="cogx-meta">{"title":"Fake"}</script>';</script>
        </head></html>"#;
        let meta = parse_index_meta(&name, html.as_bytes());
        assert_eq!(meta.title, "Real");
        Ok(())
    }
}
