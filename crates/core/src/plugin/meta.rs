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
use crate::contract::PluginShortcutMeta;
use crate::contract::PluginShortcutScope;
use crate::contract::SoloMeta;
use crate::contract::WebletMeta;
use crate::contract::WorkspacePermission;
use crate::file::validate_relative_path;

mod html;
mod jsonc;
mod readme;

use html::extract_html_fields;
use jsonc::normalize_jsonc;

pub use html::rewrite_index_title;
pub use readme::parse_index_readme;

/// 从 `index.html` 原始标签提取到的候选字段，供后续按优先级合并。
#[derive(Default)]
pub(super) struct RawHtml {
    /// `<script id="cogx-meta">` 内的 JSON 文本。
    pub(super) meta_json: String,
    pub(super) title: String,
    pub(super) description: String,
    pub(super) version: String,
    pub(super) keywords: String,
    /// 第一个图标 `<link>` 的 href 原始值。
    pub(super) icon_href: Option<String>,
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
    let shortcuts = parse_shortcuts(meta_object.and_then(|object| object.get("shortcuts")));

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
        shortcuts,
    }
}

// 解析插件快捷键声明：只收合法 id 与已知作用域；重复 id 只保留第一条；非法推荐键降级为无默认值。
fn parse_shortcuts(value: Option<&Value>) -> Vec<PluginShortcutMeta> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut output: Vec<PluginShortcutMeta> = Vec::new();
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        let Some(id) = read_string(Some(object), "id") else {
            continue;
        };
        if !valid_shortcut_id(&id) || output.iter().any(|existing| existing.id == id) {
            continue;
        }
        let title = read_string(Some(object), "title").unwrap_or_else(|| id.clone());
        let scope = match read_string(Some(object), "scope").as_deref() {
            Some("global") => PluginShortcutScope::Global,
            _ => PluginShortcutScope::Plugin,
        };
        let default = read_string(Some(object), "default")
            .and_then(|raw| crate::shortcut::normalize_accelerator(&raw).ok());
        output.push(PluginShortcutMeta {
            id,
            title,
            scope,
            default,
        });
    }
    output
}

// 快捷键 id 规则：1-32 字符，小写字母或数字开头，只含小写字母、数字、连字符与下划线。
fn valid_shortcut_id(id: &str) -> bool {
    if id.is_empty() || id.len() > 32 {
        return false;
    }
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_')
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
    if let Some(titlebar) = object.get("titlebar").and_then(|value| value.as_bool()) {
        solo.titlebar = titlebar;
    }
    if let Some(resizable) = object.get("resizable").and_then(|value| value.as_bool()) {
        solo.resizable = resizable;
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
    let mut open_external = Vec::new();
    if let Some(items) = object
        .get("openExternal")
        .and_then(|value| value.as_array())
    {
        for item in items {
            if let Some(text) = item.as_str().and_then(non_empty) {
                open_external.push(text);
            }
        }
    }
    Some(WebletMeta {
        url,
        user_agent,
        open_external,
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
