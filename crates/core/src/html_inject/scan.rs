//! HTML 顶层标签与结构扫描：跳过注释、声明与原始文本，定位 html / head / body 与 charset 元信息。

// 返回文档开头（跳过 BOM 与空白）已有 DOCTYPE 的结束位置。
pub(super) fn leading_doctype_end(bytes: &[u8]) -> Option<usize> {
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
pub(super) struct TagSpan {
    pub(super) start: usize,
    pub(super) end: usize,
}

/// 扫描得到的主要文档结构位置。
#[derive(Default)]
pub(super) struct DocumentStructure {
    pub(super) html_open: Option<TagSpan>,
    pub(super) html_close: Option<TagSpan>,
    pub(super) head_open: Option<TagSpan>,
    pub(super) head_close: Option<TagSpan>,
    pub(super) body_open: Option<TagSpan>,
    pub(super) body_close: Option<TagSpan>,
}

/// 扫描到的顶层标签：位置、小写标签名与是否闭合。
struct ScannedTag {
    span: TagSpan,
    name: String,
    closing: bool,
}

// 取下一个顶层标签；跳过注释、声明与 script/style 等原始文本内容，避免误判字符串里的标签。
fn next_document_tag(bytes: &[u8], index: &mut usize, limit: usize) -> Option<ScannedTag> {
    let limit = limit.min(bytes.len());
    while *index < limit {
        let offset = bytes[*index..limit].iter().position(|byte| *byte == b'<')?;
        let start = *index + offset;
        if bytes[start..limit].starts_with(b"<!--") {
            let position = find_bytes(bytes, start + 4, b"-->")?;
            if position + 3 > limit {
                return None;
            }
            *index = position + 3;
            continue;
        }
        if start + 1 >= limit {
            return None;
        }
        let next = bytes[start + 1];
        if next == b'!' || next == b'?' {
            let end = find_tag_end(bytes, start + 2)?;
            if end > limit {
                return None;
            }
            *index = end;
            continue;
        }
        let closing = next == b'/';
        let name_start = if closing { start + 2 } else { start + 1 };
        let name_end = scan_tag_name(bytes, name_start);
        if name_end == name_start {
            *index = start + 1;
            continue;
        }
        let end = find_tag_end(bytes, name_end)?;
        if end > limit {
            return None;
        }
        let name = ascii_lower(&bytes[name_start..name_end]);
        let self_closing = ends_with_self_closing(bytes, start, end);
        *index = end;
        if !closing && is_raw_text_tag(name.as_str()) && !self_closing {
            let next_index = find_closing_raw_tag(bytes, end, name.as_str())?;
            if next_index > limit {
                return None;
            }
            *index = next_index;
            continue;
        }
        return Some(ScannedTag {
            span: TagSpan { start, end },
            name,
            closing,
        });
    }
    None
}

// 扫描文档主要结构标签，交给统一的顶层标签迭代器处理原始文本跳过。
pub(super) fn scan_document(bytes: &[u8]) -> DocumentStructure {
    let mut structure = DocumentStructure::default();
    let mut index = 0usize;
    while let Some(tag) = next_document_tag(bytes, &mut index, bytes.len()) {
        if tag.closing {
            record_close_tag(&mut structure, tag.name.as_str(), tag.span);
        } else {
            record_open_tag(&mut structure, tag.name.as_str(), tag.span);
        }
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
pub(super) fn find_charset_meta_end(bytes: &[u8], start: usize, end: usize) -> Option<usize> {
    let limit = end.min(bytes.len());
    let mut index = start;
    while let Some(tag) = next_document_tag(bytes, &mut index, limit) {
        if tag.closing || tag.name != "meta" {
            continue;
        }
        let raw_tag = &bytes[tag.span.start..tag.span.end];
        if contains_ascii_case_insensitive(raw_tag, b"charset") {
            return Some(tag.span.end);
        }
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
