//! HTML 结构补全与页面注入：先保证 html / head / body 完整，再统一注入基础样式、引导脚本与主题样式。

mod scan;

use scan::find_charset_meta_end;
use scan::leading_doctype_end;
use scan::scan_document;

/// 插件页注入片段：引导数据在前，同源注入脚本在后。
pub fn build_plugin_injection(bootstrap_json: &str) -> String {
    format!(
        "<script id=\"cogx-bootstrap\" type=\"application/json\">{}</script><script src=\"/__plugin_api/inject.js\"></script>",
        escape_json_for_html(bootstrap_json)
    )
}

/// 宿主页只注入宿主令牌引导数据，不注入插件 `window.cogx` 脚本。
pub fn build_host_injection(bootstrap_json: &str) -> String {
    format!(
        "<script id=\"cogx-bootstrap\" type=\"application/json\">{}</script>",
        escape_json_for_html(bootstrap_json)
    )
}

/// 基础样式链接标签：统一标记 `name="cogx-base"`，固定插在 `<head>` 最前面。
pub fn build_base_link_tag(href: &str) -> String {
    format!(
        "<link rel=\"stylesheet\" name=\"cogx-base\" href=\"{}\">",
        escape_attribute(href)
    )
}

/// 组装主题样式链接：统一标记 `name="cogx-theme"`，方便前端整体删除与替换。
pub fn build_theme_link_tags(links: &[String]) -> String {
    let mut output = String::new();
    for link in links {
        output.push_str(&format!(
            "<link rel=\"stylesheet\" name=\"cogx-theme\" href=\"{}\">",
            escape_attribute(link)
        ));
    }
    output
}

/// 补全 HTML 文档结构，再把头部前缀插到 `<head>` 最前（有 charset 元信息时排在其后），
/// 把尾部落到 `</head>` 前；已有完整结构只做插入，不改写原有内容。
pub fn inject_document(html: &[u8], head_prefix: &str, head_injection: &str) -> Vec<u8> {
    let normalized = normalize_document(html);
    let structure = scan_document(&normalized);
    let Some(head_open) = structure.head_open else {
        return normalized;
    };
    let head_close_start = structure
        .head_close
        .map(|tag| tag.start)
        .unwrap_or(normalized.len());
    let prefix_position = find_charset_meta_end(&normalized, head_open.end, head_close_start)
        .unwrap_or(head_open.end)
        .min(head_close_start);
    let suffix_position = head_close_start.max(prefix_position);
    let mut output =
        Vec::with_capacity(normalized.len() + head_prefix.len() + head_injection.len());
    output.extend_from_slice(&normalized[..prefix_position]);
    output.extend_from_slice(head_prefix.as_bytes());
    output.extend_from_slice(&normalized[prefix_position..suffix_position]);
    output.extend_from_slice(head_injection.as_bytes());
    output.extend_from_slice(&normalized[suffix_position..]);
    output
}

/// 把任意 HTML 补全为完整文档：BOM 与原有 DOCTYPE 保留，缺少 doctype / html / head / body 时按序补齐。
pub fn normalize_document(html: &[u8]) -> Vec<u8> {
    let mut bytes = html.to_vec();
    let bom_end = if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        3
    } else {
        0
    };
    if leading_doctype_end(&bytes).is_none() {
        insert_text(&mut bytes, bom_end, "<!DOCTYPE html>");
    }
    let structure = scan_document(&bytes);
    if structure.html_open.is_none() {
        let position = leading_doctype_end(&bytes).unwrap_or(bom_end);
        insert_text(&mut bytes, position, "<html>");
    }
    let structure = scan_document(&bytes);
    if structure.html_close.is_none() {
        let position = bytes.len();
        insert_text(&mut bytes, position, "</html>");
    }
    let structure = scan_document(&bytes);
    if structure.head_open.is_none() {
        let position = structure.html_open.map(|tag| tag.end).unwrap_or(bom_end);
        insert_text(&mut bytes, position, "<head></head>");
    }
    let structure = scan_document(&bytes);
    if structure.head_close.is_none() {
        let position = structure
            .body_open
            .map(|tag| tag.start)
            .or_else(|| structure.html_close.map(|tag| tag.start))
            .unwrap_or(bytes.len());
        insert_text(&mut bytes, position, "</head>");
    }
    let structure = scan_document(&bytes);
    if structure.body_open.is_none() {
        let position = structure
            .head_close
            .map(|tag| tag.end)
            .or_else(|| structure.html_close.map(|tag| tag.start))
            .unwrap_or(bytes.len());
        insert_text(&mut bytes, position, "<body>");
    }
    let structure = scan_document(&bytes);
    if structure.body_close.is_none() {
        let position = structure
            .html_close
            .map(|tag| tag.start)
            .unwrap_or(bytes.len());
        insert_text(&mut bytes, position, "</body>");
    }
    bytes
}

/// 转义 JSON 里会破坏 `<script>` 的字符，同时保持 JSON 语义不变。
pub fn escape_json_for_html(json: &str) -> String {
    let mut output = String::with_capacity(json.len());
    for character in json.chars() {
        match character {
            '<' => output.push_str("\\u003c"),
            '>' => output.push_str("\\u003e"),
            '&' => output.push_str("\\u0026"),
            '\u{2028}' => output.push_str("\\u2028"),
            '\u{2029}' => output.push_str("\\u2029"),
            other => output.push(other),
        }
    }
    output
}

// 转义 HTML 属性值中的 & 与双引号，避免链接地址破坏标签结构。
fn escape_attribute(value: &str) -> String {
    value.replace('&', "&amp;").replace('"', "&quot;")
}

// 在字节串指定位置插入文本。
fn insert_text(bytes: &mut Vec<u8>, position: usize, text: &str) {
    let position = position.min(bytes.len());
    bytes.splice(position..position, text.as_bytes().iter().copied());
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::build_base_link_tag;
    use super::build_host_injection;
    use super::build_plugin_injection;
    use super::build_theme_link_tags;
    use super::escape_json_for_html;
    use super::inject_document;
    use super::normalize_document;

    // 覆盖：完整文档保留原有结构与 charset 顺序，基础样式与 bootstrap 插到 head 最前，主题链接落到 head 末尾。
    #[test]
    fn injects_into_complete_document_in_expected_order() -> anyhow::Result<()> {
        let html = b"<!DOCTYPE html><html><head><meta charset=\"utf-8\"><link rel=\"stylesheet\" href=\"/page.css\"></head><body><div>hi</div></body></html>";
        let base_link = build_base_link_tag("http://cogx.localhost:1/__cogx_base.css");
        let head_prefix = format!(
            "{base_link}{}",
            build_plugin_injection("{\"token\":\"abc\"}")
        );
        let theme_links = build_theme_link_tags(&["http://demo/theme.css".to_string()]);
        let output = inject_document(html, &head_prefix, &theme_links);
        let text = String::from_utf8(output)?;
        let charset = text.find("<meta charset=\"utf-8\">").unwrap_or(usize::MAX);
        let base = text.find("name=\"cogx-base\"").unwrap_or(usize::MAX);
        let bootstrap = text.find("cogx-bootstrap").unwrap_or(usize::MAX);
        let inject_script = text.find("/__plugin_api/inject.js").unwrap_or(usize::MAX);
        let page_css = text.find("/page.css").unwrap_or(usize::MAX);
        let theme = text.find("name=\"cogx-theme\"").unwrap_or(usize::MAX);
        let head_close = text.find("</head>").unwrap_or(usize::MAX);
        assert!(charset < base);
        assert!(base < bootstrap);
        assert!(bootstrap < inject_script);
        assert!(inject_script < page_css);
        assert!(page_css < theme);
        assert!(theme < head_close);
        assert_eq!(text.matches("cogx-bootstrap").count(), 1);
        assert!(text.contains("{\"token\":\"abc\"}"));
        Ok(())
    }

    // 覆盖：缺少 head 与 DOCTYPE 的文档先补全结构，再注入基础样式与脚本。
    #[test]
    fn completes_missing_head_and_doctype() -> anyhow::Result<()> {
        let html = b"<html><body><p>hello</p></body></html>";
        let base_link = build_base_link_tag("/__cogx_base.css");
        let prefix = format!("{base_link}{}", build_host_injection("{\"role\":\"host\"}"));
        let output = inject_document(html, &prefix, "");
        let text = String::from_utf8(output)?;
        assert!(text.starts_with("<!DOCTYPE html><html><head>"));
        let head_end = text.find("</head>").unwrap_or(usize::MAX);
        let base = text.find("name=\"cogx-base\"").unwrap_or(usize::MAX);
        let body = text.find("<body>").unwrap_or(usize::MAX);
        assert!(base < head_end);
        assert!(head_end < body);
        assert!(text.contains("<body><p>hello</p></body></html>"));
        Ok(())
    }

    // 覆盖：纯 HTML 片段自动包成完整结构，原始内容进入 body。
    #[test]
    fn wraps_fragment_into_complete_document() -> anyhow::Result<()> {
        let html = b"<div>hello</div>";
        let base_link = build_base_link_tag("/__cogx_base.css");
        let output = inject_document(html, &base_link, "");
        let text = String::from_utf8(output)?;
        assert!(text.starts_with("<!DOCTYPE html><html><head>"));
        assert!(text.contains("name=\"cogx-base\""));
        assert!(text.contains("</head><body><div>hello</div></body></html>"));
        Ok(())
    }

    // 覆盖：脚本字符串里的 <head> / </head> 不会被误判为文档结构。
    #[test]
    fn script_text_containing_head_tag_is_not_mistaken_for_structure() -> anyhow::Result<()> {
        let html = b"<!DOCTYPE html><html><body><script>var text = \"<head></head>\";</script></body></html>";
        let base_link = build_base_link_tag("/__cogx_base.css");
        let output = inject_document(html, &base_link, "");
        let text = String::from_utf8(output)?;
        let head_close = text.find("</head>").unwrap_or(usize::MAX);
        let script_start = text.find("<script>var text").unwrap_or(usize::MAX);
        assert!(head_close < script_start);
        assert_eq!(text.matches("</head>").count(), 2);
        Ok(())
    }

    // 覆盖：带 BOM 与原有 DOCTYPE 的页面保持前缀顺序，不重复补 DOCTYPE。
    #[test]
    fn keeps_bom_and_existing_doctype() -> anyhow::Result<()> {
        let mut html: Vec<u8> = vec![0xef, 0xbb, 0xbf];
        html.extend_from_slice(b"<!doctype html><html><body>hi</body></html>");
        let normalized = normalize_document(&html);
        assert!(normalized.starts_with(&[0xef, 0xbb, 0xbf]));
        let text = String::from_utf8(normalized[3..].to_vec())?;
        assert!(text.starts_with("<!doctype html><html><head></head><body>"));
        assert_eq!(text.matches("doctype").count(), 1);
        Ok(())
    }

    // 覆盖：HTML 属性中的引号与尖括号不干扰标签扫描。
    #[test]
    fn quoted_attributes_with_angle_brackets_do_not_break_structure() -> anyhow::Result<()> {
        let html = b"<html data-note=\"a > b\"><head></head><body><div title=\"<head>\">ok</div></body></html>";
        let normalized = normalize_document(html);
        let text = String::from_utf8(normalized)?;
        assert!(text.contains("<head></head><body>"));
        assert!(text.contains("title=\"<head>\""));
        Ok(())
    }

    // 覆盖：会破坏 script 标签的字符被转义，且转义后仍是等价 JSON。
    #[test]
    fn escapes_script_breaking_characters() -> anyhow::Result<()> {
        let escaped = escape_json_for_html("{\"value\":\"</script><>&\"}");
        assert!(!escaped.contains("</script>"));
        assert!(escaped.contains("\\u003c/script\\u003e"));
        assert!(escaped.contains("\\u0026"));
        let value: serde_json::Value = serde_json::from_str(&escaped)?;
        assert_eq!(value["value"], "</script><>&");
        Ok(())
    }
}
