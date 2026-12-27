//! Weblet 纯规则：站点数据 profile 标识派生、`index.html` 内容提取与同步初始化脚本组装。

use std::path::Path;

use base64::Engine;

use crate::contract::PluginId;
use crate::contract::WorkspaceId;
use crate::injection::ASSET_PLACEHOLDER_PREFIX;
use crate::injection::load_weblet_page_content;
use crate::text::find_ascii_case_insensitive;

/// 由工作区短 ID 与插件标识派生稳定的 Weblet 站点数据 profile 标识（16 字节）。
///
/// 使用两组不同种子的 FNV-1a 64 位哈希拼接，跨平台稳定且不依赖运行环境。
pub fn profile_identifier(workspace_id: &WorkspaceId, plugin_id: &PluginId) -> [u8; 16] {
    let input = format!("{}:{}", workspace_id.as_str(), plugin_id.as_str());
    let high = fnv1a_64(input.as_bytes(), 0xcbf2_9ce4_8422_2325);
    let low = fnv1a_64(input.as_bytes(), 0x8422_2325_cbf2_9ce4);
    let mut result = [0u8; 16];
    result[..8].copy_from_slice(&high.to_be_bytes());
    result[8..].copy_from_slice(&low.to_be_bytes());
    result
}

// 标准 FNV-1a 64 位哈希，允许自定义初始种子以扩展出第二段字节。
fn fnv1a_64(bytes: &[u8], seed: u64) -> u64 {
    let mut hash = seed;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// 判断目标主机是否命中 Weblet 应用内跳转白名单（大小写不敏感，不含端口）。
///
/// 支持 DNS 通配符 `*.example.com`（匹配子域但不匹配 `example.com` 本身），
/// 裸 `*`、局部通配与空项一律忽略。
pub fn host_matches_stay_in_window(host: &str, patterns: &[String]) -> bool {
    let normalized = host.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }
    for raw in patterns {
        let pattern = raw.trim().to_ascii_lowercase();
        if pattern.is_empty() {
            continue;
        }
        if let Some(suffix) = pattern.strip_prefix("*.") {
            if suffix.contains('*') || suffix.is_empty() {
                continue;
            }
            if normalized.ends_with(&format!(".{suffix}")) {
                return true;
            }
            continue;
        }
        if pattern.contains('*') {
            continue;
        }
        if normalized == pattern {
            return true;
        }
    }
    false
}

/// Weblet 同步注入内容：正文模板、样式、脚本与内联后的导航栏样式。
#[derive(Debug, Clone, Default)]
pub struct WebletInitContent {
    /// 正文 HTML（资源占位已替换为 data URL）。
    pub template_html: String,
    /// 样式文本列表（资源占位已替换为 data URL）。
    pub styles: Vec<String>,
    /// 插件自身脚本源码列表。
    pub scripts: Vec<String>,
    /// 当前工作区主题的导航栏样式（已内联资源）。
    pub navbar_css: String,
    /// 注入远程页面的文档级基础样式（主题变量 + 滚动条/选区规则子集）。
    pub base_css: String,
}

/// 读取 Weblet 插件 `index.html` 并组装同步注入内容。
pub fn load_weblet_content(package_dir: &Path) -> anyhow::Result<WebletInitContent> {
    let content = load_weblet_page_content(package_dir)?;
    let mut assets: Vec<(String, String)> = Vec::new();
    for asset in &content.assets {
        let encoded = base64::engine::general_purpose::STANDARD.encode(&asset.bytes);
        assets.push((
            asset.path.clone(),
            format!("data:{};base64,{encoded}", asset.media_type),
        ));
    }
    let template_html = replace_asset_placeholders(&content.template_html, &assets);
    let styles: Vec<String> = content
        .styles
        .iter()
        .map(|style| replace_asset_placeholders(style, &assets))
        .collect();
    Ok(WebletInitContent {
        template_html,
        styles,
        scripts: content.scripts,
        navbar_css: String::new(),
        base_css: String::new(),
    })
}

// 把 `cogx-asset://path` 占位替换成对应 data URL。
fn replace_asset_placeholders(text: &str, assets: &[(String, String)]) -> String {
    let mut output = text.to_string();
    for (path, data_url) in assets {
        let placeholder = format!("{ASSET_PLACEHOLDER_PREFIX}{path}");
        output = output.replace(&placeholder, data_url);
    }
    output
}

/// 组装 Weblet 初始化脚本：顶层帧守卫 + 引导数据 + plugin-api + 同步内容 + 导航栏样式。
pub fn build_weblet_initialization_script(
    bootstrap_json: &str,
    ipc_script: &str,
    content: &WebletInitContent,
) -> String {
    let bootstrap_literal = js_string_literal(bootstrap_json);
    let navbar_literal = js_string_literal(&content.navbar_css);
    let base_literal = js_string_literal(&content.base_css);
    let template_literal = js_string_literal(&content.template_html);
    let styles_literal = match serde_json::to_string(&content.styles) {
        Ok(value) => value,
        Err(_) => "[]".to_string(),
    };
    let mut script_blocks = String::new();
    for source in &content.scripts {
        script_blocks.push_str("      try {\n        (function () {\n");
        script_blocks.push_str(source);
        script_blocks.push_str("\n        }).call(window);\n      } catch (error) {\n        console.error(\"[cogx] weblet script failed\", error);\n      }\n");
    }
    format!(
        "(function () {{\n  try {{ if (window.top !== window) {{ return; }} }} catch (_) {{ return; }}\n  Object.defineProperty(window, \"__COGX_IPC_BOOTSTRAP__\", {{\n    value: {bootstrap_literal},\n    configurable: true,\n    enumerable: false,\n    writable: false\n  }});\n  Object.defineProperty(window, \"__COGX_NAVBAR_THEME_CSS__\", {{\n    value: {navbar_literal},\n    configurable: true,\n    enumerable: false,\n    writable: false\n  }});\n  try {{\n{ipc_script}\n  }} finally {{\n    try {{ delete window.__COGX_IPC_BOOTSTRAP__; }} catch (_) {{}}\n    try {{ delete window.__COGX_NAVBAR_THEME_CSS__; }} catch (_) {{}}\n  }}\n  function __cogxMountWebletContent() {{\n    const baseCssText = {base_literal};\n    if (baseCssText.length > 0) {{\n      const baseStyle = document.createElement(\"style\");\n      baseStyle.setAttribute(\"data-cogx-base\", \"\");\n      baseStyle.textContent = baseCssText;\n      document.head.appendChild(baseStyle);\n    }}\n    const styleTexts = {styles_literal};\n    for (let i = 0; i < styleTexts.length; i += 1) {{\n      const style = document.createElement(\"style\");\n      style.textContent = styleTexts[i];\n      document.head.appendChild(style);\n    }}\n    const container = document.createElement(\"div\");\n    container.setAttribute(\"data-cogx-weblet-content\", \"\");\n    container.innerHTML = {template_literal};\n    document.body.appendChild(container);\n{script_blocks}  }}\n  if (document.readyState === \"loading\") {{\n    document.addEventListener(\"DOMContentLoaded\", __cogxMountWebletContent, {{ once: true }});\n  }} else {{\n    __cogxMountWebletContent();\n  }}\n}})();"
    )
}

// 组装旧的仅含引导数据与 IPC 脚本的初始化脚本，保留给单测与兼容调用。
pub fn build_initialization_script(bootstrap_json: &str, ipc_script: &str) -> String {
    build_weblet_initialization_script(bootstrap_json, ipc_script, &WebletInitContent::default())
}

// 生成安全的 JS 字符串字面量，额外转义行分隔符。
fn js_string_literal(value: &str) -> String {
    let literal = match serde_json::to_string(value) {
        Ok(value) => value,
        Err(_) => "\"\"".to_string(),
    };
    literal
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// 提取 `index.html` 中 `<body>` 的内部 HTML 作为 Weblet 注入内容。
///
/// 不解析完整 DOM：只按大小写不敏感方式找 `<body` 与 `</body>`，
/// 开标签属性里的引号内 `>` 不会误判为标签结束；无 `<body>` 返回空串。
pub fn extract_body_html(html: &[u8]) -> String {
    let text = String::from_utf8_lossy(html);
    let bytes = text.as_bytes();
    let open_start = match find_body_open(bytes) {
        Some(value) => value,
        None => return String::new(),
    };
    let open_end = match find_tag_end(bytes, open_start) {
        Some(value) => value,
        None => return String::new(),
    };
    let close_start = match find_ascii_case_insensitive(bytes, b"</body", open_end) {
        Some(value) => value,
        None => bytes.len(),
    };
    String::from_utf8_lossy(&bytes[open_end..close_start]).into_owned()
}

// 查找 `<body` 起始位置，要求后一个字符是空白、`>` 或 `/`，避免命中 `<bodyxxx>`。
fn find_body_open(bytes: &[u8]) -> Option<usize> {
    let mut cursor = 0usize;
    while let Some(index) = find_ascii_case_insensitive(bytes, b"<body", cursor) {
        let after = index + 5;
        if after >= bytes.len() {
            return None;
        }
        let next = bytes[after];
        if next == b'>' || next == b'/' || next.is_ascii_whitespace() {
            return Some(index);
        }
        cursor = after;
    }
    None
}

// 从 `<body` 开始找到开标签结束位置（`>` 之后），跳过引号包裹的属性值。
fn find_tag_end(bytes: &[u8], start: usize) -> Option<usize> {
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

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::WebletInitContent;
    use super::build_initialization_script;
    use super::build_weblet_initialization_script;
    use super::extract_body_html;
    use super::host_matches_stay_in_window;
    use super::profile_identifier;
    use crate::contract::PluginId;
    use crate::contract::WorkspaceId;

    // 覆盖：初始化脚本带顶层帧守卫、引导数据字面量与清理逻辑，并内联 IPC 脚本。
    #[test]
    fn composes_initialization_script() {
        let script = build_initialization_script(
            r#"{"role":"plugin","token":"abc"}"#,
            "window.__ipcLoaded = true;",
        );
        assert!(script.contains("window.top !== window"));
        assert!(script.contains("__COGX_IPC_BOOTSTRAP__"));
        assert!(script.contains("window.__ipcLoaded = true;"));
        assert!(script.contains("delete window.__COGX_IPC_BOOTSTRAP__"));
        assert!(script.contains(r#"\"role\":\"plugin\""#));
    }

    // 覆盖：Weblet 初始化脚本把文档级基础样式（滚动条/选区子集）写入 data-cogx-base 样式标签。
    #[test]
    fn injects_weblet_base_css() {
        let content = WebletInitContent {
            base_css: "::-webkit-scrollbar{width:10px}".to_string(),
            ..Default::default()
        };
        let script = build_weblet_initialization_script("{}", "", &content);
        assert!(script.contains("data-cogx-base"));
        assert!(script.contains("::-webkit-scrollbar{width:10px}"));
    }

    // 覆盖：同一工作区与插件派生相同 profile 标识，换工作区或插件都会变化。
    #[test]
    fn profile_identifier_is_stable_and_isolated() -> anyhow::Result<()> {
        let workspace = WorkspaceId::parse("w-00")?;
        let other_workspace = WorkspaceId::parse("w-01")?;
        let plugin = PluginId::parse("local.alpha")?;
        let other_plugin = PluginId::parse("local.beta")?;
        let first = profile_identifier(&workspace, &plugin);
        assert_eq!(first, profile_identifier(&workspace, &plugin));
        assert_ne!(first, profile_identifier(&other_workspace, &plugin));
        assert_ne!(first, profile_identifier(&workspace, &other_plugin));
        Ok(())
    }

    // 覆盖：跳转白名单支持精确主机与 DNS 子域通配，忽略端口/大小写与非法模式。
    #[test]
    fn matches_stay_in_window_hosts() {
        let patterns = vec![
            "GitHub.com".to_string(),
            "*.githubassets.com".to_string(),
            "*".to_string(),
            "a*b.com".to_string(),
            "".to_string(),
        ];
        assert!(host_matches_stay_in_window("github.com", &patterns));
        assert!(host_matches_stay_in_window("GITHUB.COM", &patterns));
        assert!(host_matches_stay_in_window(
            "assets.githubassets.com",
            &patterns
        ));
        assert!(!host_matches_stay_in_window("githubassets.com", &patterns));
        assert!(!host_matches_stay_in_window("evilgithub.com", &patterns));
        assert!(!host_matches_stay_in_window("sub.evil.com", &patterns));
        assert!(!host_matches_stay_in_window("", &patterns));
    }

    // 覆盖：只提取 body 内部内容，支持属性引号里的 `>` 与大小写标签。
    #[test]
    fn extracts_body_inner_html() {
        let html = br#"<!DOCTYPE html><html><head><title>x</title></head>
            <BODY class="a" data-tip=">"><div id="app">hi</div><script>1 < 2</script></body></html>"#;
        let body = extract_body_html(html);
        assert_eq!(body, r#"<div id="app">hi</div><script>1 < 2</script>"#);
    }

    // 覆盖：缺少 body、未闭合 body 与非法 UTF-8 分别返回空串或剩余内容。
    #[test]
    fn handles_missing_unclosed_and_lossy_html() {
        assert_eq!(extract_body_html(b"<html><bodyx>no</bodyx></html>"), "");
        assert_eq!(extract_body_html(b"<html><head></head></html>"), "");
        assert_eq!(
            extract_body_html(b"<html><body><p>tail</p></html>"),
            "<p>tail</p></html>"
        );
        let lossy = extract_body_html(&[
            b'<', b'b', b'o', b'd', b'y', b'>', 0xff, b'<', b'/', b'b', b'o', b'd', b'y', b'>',
        ]);
        assert!(!lossy.is_empty());
    }
}
