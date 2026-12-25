//! 插件 HTML 解析辅助：流式提取标题/meta/图标/cogx-meta 文本，并把最终标题写回 HTML。

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use lol_html::ElementContentHandlers;
use lol_html::HtmlRewriter;
use lol_html::Selector;
use lol_html::Settings;
use lol_html::html_content::TextChunk;
use serde_json::Value;

use crate::error::CogxError;

use super::RawHtml;
use super::jsonc::normalize_jsonc;

// 用流式 HTML 重写器提取标题、meta、图标与 cogx-meta 文本；忽略脚本正文里的伪标签。
pub(super) fn extract_html_fields(html: &[u8]) -> RawHtml {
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
