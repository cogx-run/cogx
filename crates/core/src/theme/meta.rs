//! 主题 `meta.json` 解析与校验：字段缺省规则与插件一致，样式路径统一放在 `style` 下。

use serde_json::Value;

use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::error::CogxError;
use crate::file::validate_relative_path;

/// 主题样式声明：所有路径都是相对主题目录的路径，未声明的目标不加载任何 CSS。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ThemeStyle {
    /// 公共 CSS：宿主页面与一般插件页面均按顺序追加。
    pub common: Vec<String>,
    /// 控制中心专属 CSS。
    pub control: Vec<String>,
    /// 工作区主窗专属 CSS。
    pub workspace: Vec<String>,
    /// 独立程序坞窗口专属 CSS。
    pub dock: Vec<String>,
    /// 独立分屏预设窗口专属 CSS。
    pub presets: Vec<String>,
    /// 弹窗专属 CSS。
    pub dialog: Vec<String>,
    /// 一般插件页面专属 CSS。
    pub plugin: Vec<String>,
    /// 导航栏 Shadow DOM 样式，仅启用 navbar 时注入。
    pub navbar: Option<String>,
}

/// 解析后的主题元数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeMeta {
    /// 展示名称；缺省为主题名。
    pub title: String,
    /// 版本号；缺省 `0.0.0`。
    pub version: String,
    /// 作者；缺省空。
    pub author: String,
    /// 简介；缺省空。
    pub description: String,
    /// 关键字列表。
    pub keywords: Vec<String>,
    /// 支持的 UI 标识列表；`*` 表示通用主题。
    pub ui: Vec<String>,
    /// 说明书相对路径；未声明表示没有说明书。
    pub readme: Option<String>,
    /// 分目标样式声明。
    pub style: ThemeStyle,
}

/// 解析主题 `meta.json`；`ui` 必填且至少一项，所有 CSS 与 readme 路径必须合法。
pub fn parse_theme_meta(theme_name: &str, raw: &[u8]) -> anyhow::Result<ThemeMeta> {
    let value: Value = serde_json::from_slice(raw).map_err(|error| {
        CogxError::invalid_argument(format!("invalid theme meta json: {error}"))
    })?;
    let object = value
        .as_object()
        .ok_or_else(|| CogxError::invalid_argument("theme meta must be a json object"))?;
    let title = read_string(object, "title").unwrap_or_else(|| theme_name.to_string());
    let version = read_string(object, "version").unwrap_or_else(|| "0.0.0".to_string());
    let author = read_string(object, "author").unwrap_or_default();
    let description = read_string(object, "description").unwrap_or_default();
    let keywords = read_string_list(object, "keywords");
    let ui = parse_ui_list(object)?;
    let readme = match read_string(object, "readme") {
        Some(path) => {
            validate_readme_path(&path)?;
            Some(path)
        }
        None => None,
    };
    let style = parse_style(object)?;
    Ok(ThemeMeta {
        title,
        version,
        author,
        description,
        keywords,
        ui,
        readme,
        style,
    })
}

/// 校验主题标识：`<source>.<theme-name>`，主题名规则与插件名一致且不含点。
pub fn parse_theme_id(value: &str) -> anyhow::Result<(SourceId, PluginName)> {
    let Some((source_text, theme_name_text)) = value.split_once('.') else {
        return Err(CogxError::invalid_argument(
            "theme id must be in <source>.<theme-name> format",
        )
        .into());
    };
    if theme_name_text.contains('.') {
        return Err(CogxError::invalid_argument("theme id must contain exactly one dot").into());
    }
    let source = SourceId::parse(source_text)?;
    let theme_name = PluginName::parse(theme_name_text)?;
    Ok((source, theme_name))
}

// 解析必填的 ui 数组：只接受 `*` 或合法 `<source>.<ui-name>` 标识。
fn parse_ui_list(object: &serde_json::Map<String, Value>) -> anyhow::Result<Vec<String>> {
    let Some(value) = object.get("ui") else {
        return Err(CogxError::invalid_argument("theme meta requires ui").into());
    };
    let items = value
        .as_array()
        .ok_or_else(|| CogxError::invalid_argument("theme meta ui must be an array"))?;
    if items.is_empty() {
        return Err(CogxError::invalid_argument("theme meta ui must not be empty").into());
    }
    let mut result: Vec<String> = Vec::new();
    for item in items {
        let text = item
            .as_str()
            .ok_or_else(|| CogxError::invalid_argument("theme meta ui entries must be strings"))?
            .trim();
        if text != "*" {
            let Some((source_text, ui_name_text)) = text.split_once('.') else {
                return Err(CogxError::invalid_argument(format!(
                    "invalid ui id in theme meta: {text}"
                ))
                .into());
            };
            SourceId::parse(source_text)?;
            PluginName::parse(ui_name_text)?;
        }
        if !result.iter().any(|existing| existing == text) {
            result.push(text.to_string());
        }
    }
    Ok(result)
}

// 解析 style 分组：数组字段按声明顺序保留，navbar 为单个相对路径字符串。
fn parse_style(object: &serde_json::Map<String, Value>) -> anyhow::Result<ThemeStyle> {
    let style_value = match object.get("style") {
        Some(value) => value,
        None => return Ok(ThemeStyle::default()),
    };
    let style_object = style_value
        .as_object()
        .ok_or_else(|| CogxError::invalid_argument("theme meta style must be an object"))?;
    let common = parse_css_list(style_object, "common")?;
    let control = parse_css_list(style_object, "control")?;
    let workspace = parse_css_list(style_object, "workspace")?;
    let dock = parse_css_list(style_object, "dock")?;
    let presets = parse_css_list(style_object, "presets")?;
    let dialog = parse_css_list(style_object, "dialog")?;
    let plugin = parse_css_list(style_object, "plugin")?;
    let navbar = match style_object.get("navbar") {
        Some(value) => {
            let text = value
                .as_str()
                .ok_or_else(|| CogxError::invalid_argument("theme style.navbar must be a string"))?
                .trim()
                .to_string();
            validate_css_path(&text)?;
            Some(text)
        }
        None => None,
    };
    Ok(ThemeStyle {
        common,
        control,
        workspace,
        dock,
        presets,
        dialog,
        plugin,
        navbar,
    })
}

// 读取数组形式的 CSS 路径列表，每项都必须是合法相对路径。
fn parse_css_list(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> anyhow::Result<Vec<String>> {
    let Some(value) = object.get(key) else {
        return Ok(Vec::new());
    };
    let items = value.as_array().ok_or_else(|| {
        CogxError::invalid_argument(format!("theme style.{key} must be an array"))
    })?;
    let mut result: Vec<String> = Vec::new();
    for item in items {
        let text = item
            .as_str()
            .ok_or_else(|| {
                CogxError::invalid_argument(format!("theme style.{key} entries must be strings"))
            })?
            .trim()
            .to_string();
        validate_css_path(&text)?;
        result.push(text);
    }
    Ok(result)
}

/// 校验主题内 CSS 路径：只允许相对路径且必须以 `.css` 结尾。
pub fn validate_css_path(path: &str) -> anyhow::Result<()> {
    let normalized = normalize_declared_path(path)?;
    if !normalized.to_ascii_lowercase().ends_with(".css") {
        return Err(CogxError::invalid_argument(format!(
            "theme css path must end with .css: {path}"
        ))
        .into());
    }
    validate_relative_path(&normalized)?;
    Ok(())
}

/// 校验主题说明书路径：只允许相对路径且必须是 `.md` 或 `.html`。
pub fn validate_readme_path(path: &str) -> anyhow::Result<()> {
    let normalized = normalize_declared_path(path)?;
    let lower = normalized.to_ascii_lowercase();
    if !lower.ends_with(".md") && !lower.ends_with(".html") {
        return Err(CogxError::invalid_argument(format!(
            "theme readme path must end with .md or .html: {path}"
        ))
        .into());
    }
    validate_relative_path(&normalized)?;
    Ok(())
}

// 把声明的相对路径规范化为不含 `./` 前缀的包内路径，拒绝绝对路径、越界与协议。
fn normalize_declared_path(path: &str) -> anyhow::Result<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(CogxError::invalid_argument("theme file path must not be empty").into());
    }
    if trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.contains(':')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return Err(CogxError::invalid_argument(format!(
            "theme file path must be relative: {path}"
        ))
        .into());
    }
    let without_dot = trimmed.strip_prefix("./").unwrap_or(trimmed);
    if without_dot.is_empty() || without_dot == "." || without_dot == ".." {
        return Err(
            CogxError::invalid_argument(format!("theme file path is invalid: {path}")).into(),
        );
    }
    for segment in without_dot.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." || segment.starts_with('.') {
            return Err(CogxError::invalid_argument(format!(
                "theme file path contains invalid segment: {path}"
            ))
            .into());
        }
    }
    Ok(without_dot.to_string())
}

fn read_string(object: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    object
        .get(key)
        .and_then(Value::as_str)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn read_string_list(object: &serde_json::Map<String, Value>, key: &str) -> Vec<String> {
    let Some(items) = object.get(key).and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut result: Vec<String> = Vec::new();
    for item in items {
        let Some(text) = item.as_str() else {
            continue;
        };
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            result.push(trimmed.to_string());
        }
    }
    result
}
