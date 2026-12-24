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

/// 组装主题样式链接：统一标记 `name="cogx-theme"`，方便前端整体删除与替换。
pub fn build_theme_link_tags(links: &[String]) -> String {
    let mut output = String::new();
    for link in links {
        let escaped = link.replace('&', "&amp;").replace('"', "&quot;");
        output.push_str(&format!(
            "<link rel=\"stylesheet\" name=\"cogx-theme\" href=\"{escaped}\">"
        ));
    }
    output
}

/// 把主题样式链接插到 `</head>` 前，确保排在 UI 自身样式之后；没有 head 时退回文档开头注入。
pub fn inject_head_html(html: &[u8], head_injection: &str) -> Vec<u8> {
    if head_injection.is_empty() {
        return html.to_vec();
    }
    let lower = String::from_utf8_lossy(html).to_ascii_lowercase();
    let lower_bytes = lower.as_bytes();
    if let Some(index) = crate::text::find_ascii_case_insensitive(lower_bytes, b"</head>", 0) {
        let mut output = Vec::with_capacity(html.len() + head_injection.len());
        output.extend_from_slice(&html[..index]);
        output.extend_from_slice(head_injection.as_bytes());
        output.extend_from_slice(&html[index..]);
        return output;
    }
    inject_html(html, head_injection)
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

/// 把注入片段放到文档最前面。
///
/// 不解析 DOM 结构，也不要求页面存在 `<head>` 或 `<body>`，任何 HTML 都一定注入；
/// 唯一处理是跳过 UTF-8 BOM 与 `<!DOCTYPE ...>`，避免把 DOCTYPE 挤到后面进入怪癖模式。
pub fn inject_html(html: &[u8], injection: &str) -> Vec<u8> {
    let offset = find_insertion_offset(html);
    let mut output = Vec::with_capacity(html.len() + injection.len());
    output.extend_from_slice(&html[..offset]);
    output.extend_from_slice(injection.as_bytes());
    output.extend_from_slice(&html[offset..]);
    output
}

// 计算注入偏移：跳过 UTF-8 BOM、前导空白与完整 DOCTYPE 声明，保证 HTML 解析模式不变。
fn find_insertion_offset(html: &[u8]) -> usize {
    let mut start = 0usize;
    if html.starts_with(&[0xef, 0xbb, 0xbf]) {
        start = 3;
    }
    let mut index = start;
    while index < html.len() && html[index].is_ascii_whitespace() {
        index += 1;
    }
    if html.len() >= index + 9 && html[index..index + 9].eq_ignore_ascii_case(b"<!doctype") {
        let mut cursor = index + 9;
        while cursor < html.len() {
            if html[cursor] == b'>' {
                return cursor + 1;
            }
            cursor += 1;
        }
        return start;
    }
    start
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::build_host_injection;
    use super::build_plugin_injection;
    use super::escape_json_for_html;
    use super::inject_html;

    // 覆盖：注入片段落在 DOCTYPE 之后、任何页面内容之前，且只注入一次。
    #[test]
    fn injects_at_document_start_before_any_content() -> anyhow::Result<()> {
        let html = b"<!DOCTYPE html><html><head><title>pet</title></head><body>hi</body></html>";
        let injection = build_plugin_injection("{\"token\":\"abc\"}");
        let output = inject_html(html, &injection);
        let text = String::from_utf8(output)?;
        let doctype_end = text.find("<!DOCTYPE html>").unwrap_or(usize::MAX) + 15;
        let bootstrap_index = text.find("cogx-bootstrap").unwrap_or(usize::MAX);
        let script_index = text.find("/__plugin_api/inject.js").unwrap_or(usize::MAX);
        let html_index = text.find("<html>").unwrap_or(usize::MAX);
        assert!(doctype_end <= bootstrap_index);
        assert!(bootstrap_index < script_index);
        assert!(script_index < html_index);
        assert!(text.contains("{\"token\":\"abc\"}"));
        assert_eq!(text.matches("cogx-bootstrap").count(), 1);
        Ok(())
    }

    // 覆盖：没有 head/body 的 HTML 片段同样能在文档开头注入。
    #[test]
    fn injects_for_fragments_without_head_or_body() -> anyhow::Result<()> {
        let html = b"<div>hello</div>";
        let injection = build_plugin_injection("{\"token\":\"abc\"}");
        let output = inject_html(html, &injection);
        let text = String::from_utf8(output)?;
        let bootstrap_index = text.find("cogx-bootstrap").unwrap_or(usize::MAX);
        let div_index = text.find("<div>").unwrap_or(usize::MAX);
        assert!(bootstrap_index < div_index);
        Ok(())
    }

    // 覆盖：带 BOM 与 DOCTYPE 的页面保持原顺序，注入片段插在其后。
    #[test]
    fn keeps_bom_and_doctype_before_injection() -> anyhow::Result<()> {
        let mut html: Vec<u8> = vec![0xef, 0xbb, 0xbf];
        html.extend_from_slice(b"<!doctype html><html><body>hi</body></html>");
        let injection = build_host_injection("{\"role\":\"host\"}");
        let output = inject_html(&html, &injection);
        assert!(output.starts_with(&[0xef, 0xbb, 0xbf]));
        let text = String::from_utf8(output[3..].to_vec())?;
        let doctype_end = text.find("<!doctype html>").unwrap_or(usize::MAX) + 15;
        let bootstrap_index = text.find("cogx-bootstrap").unwrap_or(usize::MAX);
        assert!(doctype_end <= bootstrap_index);
        Ok(())
    }

    // 覆盖：脚本字符串里的 `</head>` 不参与结构判断，注入仍发生在开头。
    #[test]
    fn script_text_containing_head_tag_is_not_mistaken_for_structure() -> anyhow::Result<()> {
        let html =
            b"<html><head><script>var text = \"</head>\";</script></head><body></body></html>";
        let injection = build_host_injection("{\"role\":\"host\"}");
        let output = inject_html(html, &injection);
        let text = String::from_utf8(output)?;
        let bootstrap_index = text.find("cogx-bootstrap").unwrap_or(usize::MAX);
        assert!(bootstrap_index < text.find("var text").unwrap_or(usize::MAX));
        Ok(())
    }

    // 覆盖：会破坏 script 标签的字符被转义，且转义后仍是等价 JSON。
    #[test]
    fn escapes_script_breaking_characters() -> anyhow::Result<()> {
        let escaped = escape_json_for_html("{\"value\":\"</script><>&\"}");
        assert!(!escaped.contains("</script>"));
        assert!(escaped.contains("\\u003c/script\\u003e"));
        assert!(escaped.contains("\\u0026"));
        // 转义后仍是合法 JSON，解析后恢复原值
        let value: serde_json::Value = serde_json::from_str(&escaped)?;
        assert_eq!(value["value"], "</script><>&");
        Ok(())
    }
}
