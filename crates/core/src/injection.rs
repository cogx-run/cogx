//! 页面注入包解析：读取注入入口 `index.html`，提取本地样式、脚本、模板与静态资源。
//!
//! 纯规则模块：不依赖 Tauri、WebView 或网络。相对路径统一按包根解析并禁止越界，
//! 静态资源改成 `cogx-asset://<path>` 占位，页面侧再替换成 Blob URL。
//! 解析结果由宿主沿双向通信线路的页面连接推送，插件不能发送也不能订阅注入事件。

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::rc::Rc;

use lol_html::ElementContentHandlers;
use lol_html::HtmlRewriter;
use lol_html::Selector;
use lol_html::Settings;
use lol_html::html_content::Element;
use lol_html::html_content::TextChunk;

use crate::contract::identifiers::is_valid_label;
use crate::error::CogxError;
use crate::file::resolve_within_root;
use crate::file::validate_relative_path;
use crate::plugin::RESERVED_API_SEGMENT;
use crate::weblet::extract_body_html;
use crate::weblet::find_ascii_case_insensitive;

/// 宿主向页面推送注入帧时使用的内部保留事件名。
pub const INJECT_EVENT: &str = "_cogx_inject";

/// 注入包入口文件名。
pub const INJECT_ENTRY_FILE: &str = "index.html";

/// 模板与样式里的静态资源占位前缀。
pub const ASSET_PLACEHOLDER_PREFIX: &str = "cogx-asset://";

/// 注入文件角色：模板、样式、脚本或静态资源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjectRole {
    Template,
    Style,
    Script,
    Asset,
}

impl InjectRole {
    /// 帧头使用的角色文本。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Template => "template",
            Self::Style => "style",
            Self::Script => "script",
            Self::Asset => "asset",
        }
    }
}

/// 脚本执行方式：`host` 接收注入上下文并可注册清理；`page` 按普通页面脚本执行。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptMode {
    Host,
    Page,
}

impl ScriptMode {
    /// 帧头使用的脚本模式文本。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Host => "host",
            Self::Page => "page",
        }
    }
}

/// 注入包内的一个文件：元数据与原始字节一起发送到页面。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InjectFile {
    /// 包内相对路径；内联内容使用稳定的合成路径。
    pub path: String,
    /// 文件 MIME 类型。
    pub media_type: String,
    /// 文件角色。
    pub role: InjectRole,
    /// 仅脚本文件填写执行方式。
    pub script_mode: Option<ScriptMode>,
    /// 同一注入项内的处理顺序：资源 0，模板与样式在前，脚本按出现顺序在后。
    pub order: u32,
    /// 文件原始字节。
    pub bytes: Vec<u8>,
}

/// 解析完成的注入包。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InjectPackage {
    /// 注入项标识，例如 `navbar` 或 `weblet-content`。
    pub id: String,
    /// 是否挂载到 open Shadow DOM：入口 `<body data-cogx-shadow="open">` 开启。
    pub shadow: bool,
    /// 按 `order` 排好序的文件列表。
    pub files: Vec<InjectFile>,
}

// 解析阶段收集的样式草稿：本地样式表链接或内联 style 文本。
#[derive(Clone)]
struct StyleDraft {
    seq: usize,
    path: Option<String>,
    inline: String,
}

// 解析阶段收集的脚本草稿：本地脚本文件或内联 script 文本。
#[derive(Clone)]
struct ScriptDraft {
    seq: usize,
    path: Option<String>,
    inline: String,
}

// 解析阶段共享状态：各 lol_html 回调按文档顺序写入。
#[derive(Clone, Default)]
struct ParseState {
    error: Option<String>,
    shadow: bool,
    next_seq: usize,
    styles: Vec<StyleDraft>,
    scripts: Vec<ScriptDraft>,
    img_assets: Vec<String>,
    active_style: Option<usize>,
    active_script: Option<usize>,
}

// 引用分类：本地相对路径或外部地址。
enum Reference<'a> {
    Local(&'a str),
    External,
}

/// 加载并解析一个注入包：读取入口 HTML、提取本地样式与脚本、收集静态资源。
pub fn load_inject_package(
    id: &str,
    package_dir: &Path,
    script_mode: ScriptMode,
) -> anyhow::Result<InjectPackage> {
    if !is_valid_label(id) {
        return Err(CogxError::invalid_argument(format!("invalid inject id: {id}")).into());
    }
    let html = read_package_file(package_dir, INJECT_ENTRY_FILE)?;
    let (rewritten, parsed) = rewrite_html(&html)?;
    if let Some(error) = parsed.error {
        return Err(anyhow::anyhow!(error));
    }
    let template = extract_body_html(&rewritten);

    let mut asset_paths: BTreeSet<String> = BTreeSet::new();
    for path in &parsed.img_assets {
        asset_paths.insert(path.clone());
    }

    let mut style_files: Vec<(usize, InjectFile)> = Vec::new();
    for draft in &parsed.styles {
        let base_dir = draft
            .path
            .as_deref()
            .map(parent_dir)
            .unwrap_or_default()
            .to_string();
        let css_text = match &draft.path {
            Some(path) => {
                let bytes = read_package_file(package_dir, path)?;
                String::from_utf8_lossy(&bytes).into_owned()
            }
            None => draft.inline.clone(),
        };
        let (rewritten_css, refs) = rewrite_css_urls(&css_text, &base_dir)?;
        for path in refs {
            asset_paths.insert(path);
        }
        let path = match &draft.path {
            Some(path) => path.clone(),
            None => format!("inline-style-{}.css", draft.seq),
        };
        style_files.push((
            draft.seq,
            InjectFile {
                path,
                media_type: "text/css".to_string(),
                role: InjectRole::Style,
                script_mode: None,
                order: 0,
                bytes: rewritten_css.into_bytes(),
            },
        ));
    }
    style_files.sort_by_key(|(seq, _)| *seq);

    let mut script_files: Vec<(usize, InjectFile)> = Vec::new();
    for draft in &parsed.scripts {
        let (path, bytes) = match &draft.path {
            Some(path) => (path.clone(), read_package_file(package_dir, path)?),
            None => (
                format!("inline-script-{}.js", draft.seq),
                draft.inline.as_bytes().to_vec(),
            ),
        };
        script_files.push((
            draft.seq,
            InjectFile {
                path,
                media_type: "text/javascript".to_string(),
                role: InjectRole::Script,
                script_mode: Some(script_mode),
                order: 0,
                bytes,
            },
        ));
    }
    script_files.sort_by_key(|(seq, _)| *seq);

    let mut files: Vec<InjectFile> = Vec::new();
    for path in asset_paths {
        let bytes = read_package_file(package_dir, &path)?;
        files.push(InjectFile {
            path: path.clone(),
            media_type: media_type_for_path(&path).to_string(),
            role: InjectRole::Asset,
            script_mode: None,
            order: 0,
            bytes,
        });
    }
    let mut order: u32 = 1;
    if !template.is_empty() {
        files.push(InjectFile {
            path: "template.html".to_string(),
            media_type: "text/html".to_string(),
            role: InjectRole::Template,
            script_mode: None,
            order,
            bytes: template.into_bytes(),
        });
        order += 1;
    }
    for (_, mut file) in style_files {
        file.order = order;
        order += 1;
        files.push(file);
    }
    for (_, mut file) in script_files {
        file.order = order;
        order += 1;
        files.push(file);
    }
    Ok(InjectPackage {
        id: id.to_string(),
        shadow: parsed.shadow,
        files,
    })
}

// 用流式重写器移除本地样式/脚本标签、改写图片地址，并收集内联文本。
fn rewrite_html(html: &[u8]) -> anyhow::Result<(Vec<u8>, ParseState)> {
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
        match resolve_reference("", raw) {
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
                match resolve_reference("", raw) {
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
        match resolve_reference("", raw) {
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

// 区分本地相对引用与外部地址：空引用、锚点、协议相对地址与带协议地址都原样保留。
fn classify_reference(reference: &str) -> Reference<'_> {
    let trimmed = reference.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
        return Reference::External;
    }
    let without_query = match trimmed.split(['?', '#']).next() {
        Some(value) if !value.is_empty() => value,
        _ => return Reference::External,
    };
    if without_query.starts_with('/') {
        return Reference::Local(without_query);
    }
    let head = match without_query.split('/').next() {
        Some(value) => value,
        None => return Reference::External,
    };
    if head.contains(':') {
        return Reference::External;
    }
    Reference::Local(without_query)
}

// 把引用解析为包内规范化相对路径：允许 `./` 与相对当前目录的 `..`，越界直接报错。
fn resolve_reference(base_dir: &str, raw: &str) -> anyhow::Result<String> {
    let mut segments: Vec<&str> = Vec::new();
    if !raw.starts_with('/') {
        for segment in base_dir.split('/') {
            if !segment.is_empty() {
                segments.push(segment);
            }
        }
    }
    for segment in raw.split('/') {
        match segment {
            "" | "." => continue,
            ".." => {
                if segments.pop().is_none() {
                    return Err(CogxError::invalid_argument(format!(
                        "inject path escapes package root: {raw}"
                    ))
                    .into());
                }
            }
            other => {
                if other == RESERVED_API_SEGMENT {
                    return Err(CogxError::invalid_argument(format!(
                        "inject path uses reserved segment: {raw}"
                    ))
                    .into());
                }
                if other.contains('\\') || other.contains('\0') {
                    return Err(CogxError::invalid_argument(format!(
                        "inject path contains illegal character: {raw}"
                    ))
                    .into());
                }
                segments.push(other);
            }
        }
    }
    if segments.is_empty() {
        return Err(CogxError::invalid_argument(format!("inject path is empty: {raw}")).into());
    }
    let joined = segments.join("/");
    validate_relative_path(&joined)?;
    Ok(joined)
}

// 读取包内普通文件：复用路径安全规则，符号链接逃逸与目录都拒绝。
fn read_package_file(package_dir: &Path, relative: &str) -> anyhow::Result<Vec<u8>> {
    let resolved = resolve_within_root(package_dir, relative)?;
    let metadata = fs::symlink_metadata(&resolved).map_err(|error| {
        CogxError::internal(format!(
            "failed to inspect inject file {relative} in {}: {error}",
            package_dir.display()
        ))
    })?;
    if !metadata.is_file() {
        return Err(CogxError::invalid_argument(format!(
            "inject file is not a regular file: {relative}"
        ))
        .into());
    }
    fs::read(&resolved).map_err(|error| {
        CogxError::internal(format!(
            "failed to read inject file {relative} in {}: {error}",
            package_dir.display()
        ))
        .into()
    })
}

// 取相对路径所在目录；没有斜杠时是包根。
fn parent_dir(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some((directory, _)) => directory,
        None => "",
    }
}

// 改写 CSS 文本里的本地 `url(...)` 为资源占位，并返回引用的资源路径。
fn rewrite_css_urls(css: &str, base_dir: &str) -> anyhow::Result<(String, Vec<String>)> {
    let bytes = css.as_bytes();
    let mut output: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut asset_paths: Vec<String> = Vec::new();
    let mut cursor = 0usize;
    while let Some(found) = find_ascii_case_insensitive(bytes, b"url(", cursor) {
        if found > 0 {
            let previous = bytes[found - 1];
            if previous.is_ascii_alphanumeric() || previous == b'-' || previous == b'_' {
                output.extend_from_slice(&bytes[cursor..found + 4]);
                cursor = found + 4;
                continue;
            }
        }
        output.extend_from_slice(&bytes[cursor..found + 4]);
        let mut index = found + 4;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let quote = if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
            let mark = bytes[index];
            index += 1;
            Some(mark)
        } else {
            None
        };
        let value_start = index;
        let value_end;
        let after_value;
        if let Some(mark) = quote {
            while index < bytes.len() && bytes[index] != mark {
                index += 1;
            }
            if index >= bytes.len() {
                return Err(CogxError::invalid_argument("css url string is not terminated").into());
            }
            value_end = index;
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index >= bytes.len() || bytes[index] != b')' {
                return Err(CogxError::invalid_argument("css url is not closed").into());
            }
            after_value = index + 1;
        } else {
            while index < bytes.len() && bytes[index] != b')' {
                index += 1;
            }
            if index >= bytes.len() {
                return Err(CogxError::invalid_argument("css url is not closed").into());
            }
            value_end = index;
            after_value = index + 1;
        }
        let value = String::from_utf8_lossy(&bytes[value_start..value_end])
            .trim()
            .to_string();
        match classify_reference(&value) {
            Reference::Local(raw) => {
                let path = resolve_reference(base_dir, raw)?;
                if !asset_paths.contains(&path) {
                    asset_paths.push(path.clone());
                }
                output.push(b'"');
                output.extend_from_slice(ASSET_PLACEHOLDER_PREFIX.as_bytes());
                output.extend_from_slice(path.as_bytes());
                output.push(b'"');
                output.push(b')');
            }
            Reference::External => {
                output.extend_from_slice(&bytes[found + 4..after_value]);
            }
        }
        cursor = after_value;
    }
    output.extend_from_slice(&bytes[cursor..]);
    let rewritten = String::from_utf8(output)
        .map_err(|error| CogxError::internal(format!("css output is not utf-8: {error}")))?;
    Ok((rewritten, asset_paths))
}

// 按扩展名推断静态资源 MIME 类型；未知扩展名回退二进制流。
fn media_type_for_path(path: &str) -> &'static str {
    let extension = match path.rsplit_once('.') {
        Some((_, value)) => value.to_ascii_lowercase(),
        None => return "application/octet-stream",
    };
    match extension.as_str() {
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "txt" => "text/plain",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
