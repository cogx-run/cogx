//! Weblet 页面内容解析：读取插件 `index.html`，提取正文、样式、脚本与本地静态资源。
//!
//! 纯规则模块：不依赖 Tauri、WebView 或网络。相对路径统一按包根解析并禁止越界，
//! 静态资源改成 `cogx-asset://<path>` 占位，由 Weblet 初始化脚本替换成 data URL 同步注入。

use cogx_fs as fs;
use std::collections::BTreeSet;
use std::path::Path;

use crate::error::CogxError;
use crate::file::resolve_within_root;
use crate::file::validate_relative_path;
use crate::plugin::RESERVED_API_SEGMENT;

mod css;
mod html;

use css::rewrite_css_urls;
use html::rewrite_html;

use crate::weblet::extract_body_html;

/// 宿主向页面推送注入帧时使用的内部保留事件名。
pub const INJECT_EVENT: &str = crate::contract::PLUGIN_INTERNAL_INJECT_EVENT;

/// Weblet 内容入口文件名。
pub const WEBLET_ENTRY_FILE: &str = "index.html";

/// 模板与样式里的静态资源占位前缀。
pub const ASSET_PLACEHOLDER_PREFIX: &str = "cogx-asset://";

/// Weblet 页面引用的一个本地静态资源。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebletAsset {
    /// 包内相对路径。
    pub path: String,
    /// 文件 MIME 类型。
    pub media_type: String,
    /// 文件原始字节。
    pub bytes: Vec<u8>,
}

/// 解析完成的 Weblet 页面内容：正文模板、样式、脚本与本地静态资源。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WebletPageContent {
    /// 正文 HTML（资源占位尚未替换为 data URL）。
    pub template_html: String,
    /// 样式文本列表（资源占位尚未替换为 data URL）。
    pub styles: Vec<String>,
    /// 插件自身脚本源码列表。
    pub scripts: Vec<String>,
    /// 按路径排序的本地静态资源列表。
    pub assets: Vec<WebletAsset>,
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
enum Reference {
    Local(String),
    External,
}

/// 读取 Weblet 插件 `index.html`，提取正文、样式、脚本与本地静态资源。
pub fn load_weblet_page_content(package_dir: &Path) -> anyhow::Result<WebletPageContent> {
    let html = read_package_file(package_dir, WEBLET_ENTRY_FILE)?;
    let (rewritten, parsed) = rewrite_html(&html)?;
    if let Some(error) = parsed.error {
        return Err(anyhow::anyhow!(error));
    }
    let template_html = extract_body_html(&rewritten);

    let mut asset_paths: BTreeSet<String> = BTreeSet::new();
    for path in &parsed.img_assets {
        asset_paths.insert(path.clone());
    }

    let mut style_files: Vec<(usize, String)> = Vec::new();
    // 逐个样式源读取并改写 CSS url() 占位，收集引用资源并保留原始出现顺序。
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
        style_files.push((draft.seq, rewritten_css));
    }
    style_files.sort_by_key(|(seq, _)| *seq);
    let styles: Vec<String> = style_files.into_iter().map(|(_, css)| css).collect();

    let mut script_files: Vec<(usize, String)> = Vec::new();
    // 逐个脚本源读取并保留出现顺序；脚本统一按普通页面脚本同步执行。
    for draft in &parsed.scripts {
        let source = match &draft.path {
            Some(path) => {
                let bytes = read_package_file(package_dir, path)?;
                String::from_utf8_lossy(&bytes).into_owned()
            }
            None => draft.inline.clone(),
        };
        script_files.push((draft.seq, source));
    }
    script_files.sort_by_key(|(seq, _)| *seq);
    let scripts: Vec<String> = script_files.into_iter().map(|(_, source)| source).collect();

    let mut assets: Vec<WebletAsset> = Vec::new();
    // 读取所有被模板或样式引用的本地资源；缺失或越界在这里直接报错。
    for path in asset_paths {
        let bytes = read_package_file(package_dir, &path)?;
        assets.push(WebletAsset {
            media_type: media_type_for_path(&path).to_string(),
            path,
            bytes,
        });
    }
    Ok(WebletPageContent {
        template_html,
        styles,
        scripts,
        assets,
    })
}

// 区分本地相对引用与外部地址：空引用、锚点、协议相对地址与带协议地址都原样保留。
fn classify_reference(reference: &str) -> Reference {
    let trimmed = reference.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
        return Reference::External;
    }
    let without_query = match trimmed.split(['?', '#']).next() {
        Some(value) if !value.is_empty() => value,
        _ => return Reference::External,
    };
    if without_query.starts_with('/') {
        return Reference::Local(without_query.to_string());
    }
    let head = match without_query.split('/').next() {
        Some(value) => value,
        None => return Reference::External,
    };
    if head.contains(':') {
        return Reference::External;
    }
    Reference::Local(without_query.to_string())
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
                        "weblet path contains illegal character: {raw}"
                    ))
                    .into());
                }
                segments.push(other);
            }
        }
    }
    if segments.is_empty() {
        return Err(CogxError::invalid_argument(format!("weblet path is empty: {raw}")).into());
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
            "failed to inspect weblet file {relative} in {}: {error}",
            package_dir.display()
        ))
    })?;
    if !metadata.is_file() {
        return Err(CogxError::invalid_argument(format!(
            "weblet file is not a regular file: {relative}"
        ))
        .into());
    }
    fs::read(&resolved).map_err(|error| {
        CogxError::internal(format!(
            "failed to read weblet file {relative} in {}: {error}",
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

/// 按扩展名推断静态资源 MIME 类型；未知扩展名回退二进制流。
pub fn media_type_for_path(path: &str) -> &'static str {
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
