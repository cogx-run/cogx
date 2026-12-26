//! HTML 结构补全与页面注入：先保证 html / head / body 完整，再统一注入基础样式、引导脚本与主题样式。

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

// 返回文档开头（跳过 BOM 与空白）已有 DOCTYPE 的结束位置。
fn leading_doctype_end(bytes: &[u8]) -> Option<usize> {
    let start = if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        3
    } else {
        0
    };
    let mut index = start;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if bytes.len() < index + 9 || !bytes[index..index + 9].eq_ignore_ascii_case(b"<!doctype") {
        return None;
    }
    find_tag_end(bytes, index + 9)
}

/// 结构标签位置：start 为 `<` 下标，end 为 `>` 之后的下标。
#[derive(Clone, Copy)]
struct TagSpan {
    start: usize,
    end: usize,
}

/// 扫描得到的主要文档结构位置。
#[derive(Default)]
struct DocumentStructure {
    html_open: Option<TagSpan>,
    html_close: Option<TagSpan>,
    head_open: Option<TagSpan>,
    head_close: Option<TagSpan>,
    body_open: Option<TagSpan>,
    body_close: Option<TagSpan>,
}

// 扫描文档主要结构标签；跳过注释与 script/style 等原始文本内容，避免误判字符串里的标签。
fn scan_document(bytes: &[u8]) -> DocumentStructure {
    let mut structure = DocumentStructure::default();
    let mut index = 0usize;
    while index < bytes.len() {
        let Some(offset) = bytes[index..].iter().position(|byte| *byte == b'<') else {
            break;
        };
        let start = index + offset;
        if bytes[start..].starts_with(b"<!--") {
            match find_bytes(bytes, start + 4, b"-->") {
                Some(position) => {
                    index = position + 3;
                    continue;
                }
                None => break,
            }
        }
        if start + 1 >= bytes.len() {
            break;
        }
        let next = bytes[start + 1];
        if next == b'!' || next == b'?' {
            match find_tag_end(bytes, start + 2) {
                Some(end) => {
                    index = end;
                    continue;
                }
                None => break,
            }
        }
        let closing = next == b'/';
        let name_start = if closing { start + 2 } else { start + 1 };
        let name_end = scan_tag_name(bytes, name_start);
        if name_end == name_start {
            index = start + 1;
            continue;
        }
        let Some(end) = find_tag_end(bytes, name_end) else {
            break;
        };
        let name = ascii_lower(&bytes[name_start..name_end]);
        let span = TagSpan { start, end };
        if closing {
            record_close_tag(&mut structure, name.as_str(), span);
            index = end;
            continue;
        }
        record_open_tag(&mut structure, name.as_str(), span);
        let self_closing = ends_with_self_closing(bytes, start, end);
        if is_raw_text_tag(name.as_str()) && !self_closing {
            match find_closing_raw_tag(bytes, end, &name) {
                Some(next_index) => {
                    index = next_index;
                    continue;
                }
                None => break,
            }
        }
        index = end;
    }
    structure
}

// 记录首次出现的结构开放标签。
fn record_open_tag(structure: &mut DocumentStructure, name: &str, span: TagSpan) {
    match name {
        "html" if structure.html_open.is_none() => structure.html_open = Some(span),
        "head" if structure.head_open.is_none() => structure.head_open = Some(span),
        "body" if structure.body_open.is_none() => structure.body_open = Some(span),
        _ => {}
    }
}

// 记录首次出现的结构闭合标签。
fn record_close_tag(structure: &mut DocumentStructure, name: &str, span: TagSpan) {
    match name {
        "html" if structure.html_close.is_none() => structure.html_close = Some(span),
        "head" if structure.head_close.is_none() => structure.head_close = Some(span),
        "body" if structure.body_close.is_none() => structure.body_close = Some(span),
        _ => {}
    }
}

// 判断标签是否为原始文本元素：其内部内容不参与标签结构扫描。
fn is_raw_text_tag(name: &str) -> bool {
    matches!(
        name,
        "script"
            | "style"
            | "title"
            | "textarea"
            | "xmp"
            | "iframe"
            | "noembed"
            | "noframes"
            | "plaintext"
    )
}

// 查找原始文本元素的闭合标签，返回闭合标签 `>` 之后的位置。
fn find_closing_raw_tag(bytes: &[u8], from: usize, name: &str) -> Option<usize> {
    let mut index = from;
    while index + 2 < bytes.len() {
        let offset = bytes[index..].iter().position(|byte| *byte == b'<')?;
        let start = index + offset;
        if bytes.get(start + 1) == Some(&b'/') {
            let name_start = start + 2;
            let name_end = scan_tag_name(bytes, name_start);
            if ascii_lower(&bytes[name_start..name_end]) == name {
                let boundary = bytes.get(name_end).copied();
                let valid_boundary = match boundary {
                    None => true,
                    Some(value) => value == b'>' || value.is_ascii_whitespace() || value == b'/',
                };
                if valid_boundary {
                    return find_tag_end(bytes, name_end);
                }
            }
        }
        index = start + 1;
    }
    None
}

// 在 head 范围内查找首个 charset 元信息的结束位置，保证基础样式插在它后面不挤占编码声明窗口。
fn find_charset_meta_end(bytes: &[u8], start: usize, end: usize) -> Option<usize> {
    let limit = end.min(bytes.len());
    let mut index = start;
    while index < limit {
        let offset = bytes[index..limit].iter().position(|byte| *byte == b'<')?;
        let tag_start = index + offset;
        if bytes[tag_start..limit].starts_with(b"<!--") {
            match find_bytes(bytes, tag_start + 4, b"-->") {
                Some(position) if position + 3 <= limit => {
                    index = position + 3;
                    continue;
                }
                _ => return None,
            }
        }
        if tag_start + 1 >= limit {
            return None;
        }
        let next = bytes[tag_start + 1];
        if next == b'!' || next == b'?' {
            match find_tag_end(bytes, tag_start + 2) {
                Some(tag_end) if tag_end <= limit => {
                    index = tag_end;
                    continue;
                }
                _ => return None,
            }
        }
        let closing = next == b'/';
        let name_start = if closing {
            tag_start + 2
        } else {
            tag_start + 1
        };
        let name_end = scan_tag_name(bytes, name_start);
        let tag_end = find_tag_end(bytes, name_end)?;
        if tag_end > limit {
            return None;
        }
        if !closing {
            let name = ascii_lower(&bytes[name_start..name_end]);
            if name == "meta"
                && contains_ascii_case_insensitive(&bytes[tag_start..tag_end], b"charset")
            {
                return Some(tag_end);
            }
            if is_raw_text_tag(name.as_str()) && !ends_with_self_closing(bytes, tag_start, tag_end)
            {
                match find_closing_raw_tag(bytes, tag_end, name.as_str()) {
                    Some(next_index) if next_index <= limit => {
                        index = next_index;
                        continue;
                    }
                    _ => return None,
                }
            }
        }
        index = tag_end;
    }
    None
}

// 查找标签名结束位置：只接受字母、数字、连字符、下划线与冒号。
fn scan_tag_name(bytes: &[u8], start: usize) -> usize {
    let mut index = start;
    while index < bytes.len() {
        let value = bytes[index];
        let valid =
            value.is_ascii_alphanumeric() || value == b'-' || value == b'_' || value == b':';
        if !valid {
            break;
        }
        index += 1;
    }
    index
}

// 查找标签结束的 `>`，引号内的 `>` 不视为结束。
fn find_tag_end(bytes: &[u8], from: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    let mut index = from;
    while index < bytes.len() {
        let value = bytes[index];
        if let Some(active) = quote {
            if value == active {
                quote = None;
            }
        } else if value == b'"' || value == b'\'' {
            quote = Some(value);
        } else if value == b'>' {
            return Some(index + 1);
        }
        index += 1;
    }
    None
}

// 判断标签是否以 `/>` 自闭合结束（忽略 `>` 前空白）。
fn ends_with_self_closing(bytes: &[u8], start: usize, end: usize) -> bool {
    if end < 2 || end > bytes.len() {
        return false;
    }
    let mut index = end - 2;
    while index > start && bytes[index].is_ascii_whitespace() {
        index -= 1;
    }
    bytes[index] == b'/'
}

// 在字节串中查找指定字节序列。
fn find_bytes(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || from >= bytes.len() {
        return None;
    }
    bytes[from..]
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|offset| from + offset)
}

// ASCII 小写转换，避免对整份 HTML 做 Unicode 分配。
fn ascii_lower(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len());
    for byte in bytes {
        output.push(byte.to_ascii_lowercase() as char);
    }
    output
}

// 查找 ASCII 大小写不敏感的子串。
fn contains_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return needle.is_empty();
    }
    for window in haystack.windows(needle.len()) {
        if window.eq_ignore_ascii_case(needle) {
            return true;
        }
    }
    false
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
