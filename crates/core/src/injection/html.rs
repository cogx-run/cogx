// HTML 注入入口重写：移除本地样式/脚本标签、改写图片地址并收集内联文本。

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use lol_html::ElementContentHandlers;
use lol_html::HtmlRewriter;
use lol_html::Selector;
use lol_html::Settings;
use lol_html::html_content::Element;
use lol_html::html_content::TextChunk;

use super::ASSET_PLACEHOLDER_PREFIX;
use super::ParseState;
use super::Reference;
use super::ScriptDraft;
use super::StyleDraft;
use super::classify_reference;
use super::resolve_reference;

/// 用流式重写器移除本地样式/脚本标签、改写图片地址，并收集内联文本。
///
/// 思路：按标签注册处理器并共享 `ParseState`，本地资源改成占位后移除标签，内联文本按出现序暂存。
pub(super) fn rewrite_html(html: &[u8]) -> anyhow::Result<(Vec<u8>, ParseState)> {
    let state = Rc::new(RefCell::new(ParseState::default()));
    let link_selector: Selector = "link".parse()?;
    let style_selector: Selector = "style".parse()?;
    let script_selector: Selector = "script".parse()?;
    let img_selector: Selector = "img".parse()?;
    let body_selector: Selector = "body".parse()?;

    let body_state = Rc::clone(&state);
    let body_handlers = ElementContentHandlers::default().element(move |element: &mut Element| {
        let mut guard = body_state.borrow_mut();
        if let Some(value) = element.get_attribute("data-cogx-shadow")
            && value.trim().eq_ignore_ascii_case("open")
        {
            guard.shadow = true;
        }
        Ok(())
    });

    let link_state = Rc::clone(&state);
    let link_handlers = ElementContentHandlers::default().element(move |element: &mut Element| {
        let mut guard = link_state.borrow_mut();
        if guard.error.is_some() {
            element.remove();
            return Ok(());
        }
        let rel = match element.get_attribute("rel") {
            Some(value) => value.to_ascii_lowercase(),
            None => return Ok(()),
        };
        let is_stylesheet = rel
            .split_ascii_whitespace()
            .any(|token| token == "stylesheet");
        if !is_stylesheet {
            return Ok(());
        }
        let href = match element.get_attribute("href") {
            Some(value) => value,
            None => return Ok(()),
        };
        let Reference::Local(raw) = classify_reference(&href) else {
            return Ok(());
        };
        match resolve_reference("", &raw) {
            Ok(path) => {
                let seq = guard.next_seq;
                guard.next_seq += 1;
                guard.styles.push(StyleDraft {
                    seq,
                    path: Some(path),
                    inline: String::new(),
                });
                element.remove();
            }
            Err(error) => {
                guard.error = Some(error.to_string());
                element.remove();
            }
        }
        Ok(())
    });

    let style_element_state = Rc::clone(&state);
    let style_text_state = Rc::clone(&state);
    let style_handlers = ElementContentHandlers::default()
        .element(move |element: &mut Element| {
            let mut guard = style_element_state.borrow_mut();
            if guard.error.is_some() {
                element.remove();
                return Ok(());
            }
            let seq = guard.next_seq;
            guard.next_seq += 1;
            let index = guard.styles.len();
            guard.styles.push(StyleDraft {
                seq,
                path: None,
                inline: String::new(),
            });
            guard.active_style = Some(index);
            element.remove();
            Ok(())
        })
        .text(move |chunk: &mut TextChunk| {
            let mut guard = style_text_state.borrow_mut();
            if let Some(index) = guard.active_style {
                guard.styles[index].inline.push_str(chunk.as_str());
            }
            Ok(())
        });

    let script_element_state = Rc::clone(&state);
    let script_text_state = Rc::clone(&state);
    let script_handlers = ElementContentHandlers::default()
        .element(move |element: &mut Element| {
            let mut guard = script_element_state.borrow_mut();
            guard.active_script = None;
            if guard.error.is_some() {
                element.remove();
                return Ok(());
            }
            let is_meta = element.get_attribute("id").as_deref() == Some("cogx-meta");
            if is_meta {
                element.remove();
                return Ok(());
            }
            let is_script_type = match element.get_attribute("type") {
                Some(value) => is_javascript_type(&value),
                None => true,
            };
            if let Some(src) = element.get_attribute("src") {
                if !is_script_type {
                    return Ok(());
                }
                let Reference::Local(raw) = classify_reference(&src) else {
                    return Ok(());
                };
                match resolve_reference("", &raw) {
                    Ok(path) => {
                        let seq = guard.next_seq;
                        guard.next_seq += 1;
                        guard.scripts.push(ScriptDraft {
                            seq,
                            path: Some(path),
                            inline: String::new(),
                        });
                        element.remove();
                    }
                    Err(error) => {
                        guard.error = Some(error.to_string());
                        element.remove();
                    }
                }
                return Ok(());
            }
            if !is_script_type {
                return Ok(());
            }
            let seq = guard.next_seq;
            guard.next_seq += 1;
            let index = guard.scripts.len();
            guard.scripts.push(ScriptDraft {
                seq,
                path: None,
                inline: String::new(),
            });
            guard.active_script = Some(index);
            element.remove();
            Ok(())
        })
        .text(move |chunk: &mut TextChunk| {
            let mut guard = script_text_state.borrow_mut();
            if let Some(index) = guard.active_script {
                guard.scripts[index].inline.push_str(chunk.as_str());
            }
            Ok(())
        });

    let img_state = Rc::clone(&state);
    let img_handlers = ElementContentHandlers::default().element(move |element: &mut Element| {
        let mut guard = img_state.borrow_mut();
        if guard.error.is_some() {
            return Ok(());
        }
        let src = match element.get_attribute("src") {
            Some(value) => value,
            None => return Ok(()),
        };
        let Reference::Local(raw) = classify_reference(&src) else {
            return Ok(());
        };
        match resolve_reference("", &raw) {
            Ok(path) => {
                guard.img_assets.push(path.clone());
                let placeholder = format!("{ASSET_PLACEHOLDER_PREFIX}{path}");
                if let Err(error) = element.set_attribute("src", &placeholder) {
                    guard.error = Some(error.to_string());
                }
            }
            Err(error) => {
                guard.error = Some(error.to_string());
            }
        }
        Ok(())
    });

    let settings = Settings::new()
        .append_element_content_handler((Cow::Owned(link_selector), link_handlers))
        .append_element_content_handler((Cow::Owned(style_selector), style_handlers))
        .append_element_content_handler((Cow::Owned(script_selector), script_handlers))
        .append_element_content_handler((Cow::Owned(img_selector), img_handlers))
        .append_element_content_handler((Cow::Owned(body_selector), body_handlers));
    let mut output: Vec<u8> = Vec::with_capacity(html.len());
    let mut rewriter = HtmlRewriter::new(settings, |chunk: &[u8]| {
        output.extend_from_slice(chunk);
    });
    rewriter.write(html)?;
    rewriter.end()?;
    let parsed = match Rc::try_unwrap(state) {
        Ok(cell) => cell.into_inner(),
        Err(shared) => shared.borrow().clone(),
    };
    Ok((output, parsed))
}

// 判断 script 的 type 是否为可执行脚本；空值与常见 JS MIME 视为脚本。
fn is_javascript_type(value: &str) -> bool {
    let normalized = value.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return true;
    }
    matches!(
        normalized.as_str(),
        "module"
            | "text/javascript"
            | "application/javascript"
            | "text/ecmascript"
            | "application/ecmascript"
    )
}
