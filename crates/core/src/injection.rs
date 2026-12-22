//! 页面注入包解析：读取注入入口 `index.html`，提取本地样式、脚本、模板与静态资源。
//!
//! 纯规则模块：不依赖 Tauri、WebView 或网络。相对路径统一按包根解析并禁止越界，
//! 静态资源改成 `cogx-asset://<path>` 占位，页面侧再替换成 Blob URL。
//! 解析结果由宿主沿双向通信线路的页面连接推送，插件不能发送也不能订阅注入事件。

use cogx_fs as fs;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use crate::contract::identifiers::is_valid_label;
use crate::error::CogxError;
use crate::file::is_hidden_name;
use crate::file::resolve_within_root;
use crate::file::validate_relative_path;
use crate::plugin::RESERVED_API_SEGMENT;
use crate::plugin::is_inject_package_name;

mod css;
mod html;

use css::rewrite_css_urls;
use html::rewrite_html;

use crate::weblet::extract_body_html;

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
enum Reference {
    Local(String),
    External,
}

/// 扫描内置注入包根目录：`_inject*` 下的每个直接子目录都是一个注入项，按标识排序。
pub fn scan_inject_items(root: &Path) -> Vec<(String, PathBuf)> {
    let mut items: BTreeMap<String, PathBuf> = BTreeMap::new();
    let entries = match fs::read_dir(root) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let mut containers: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(_) => continue,
        };
        let file_type = match entry.file_type() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !file_type.is_dir() {
            continue;
        }
        let name = match entry.file_name().into_string() {
            Ok(value) => value,
            Err(_) => continue,
        };
        if is_hidden_name(&name) || !is_inject_package_name(&name) {
            continue;
        }
        containers.push(entry.path());
    }
    containers.sort();
    for container in containers {
        let children = match fs::read_dir(&container) {
            Ok(value) => value,
            Err(_) => continue,
        };
        for child in children {
            let child = match child {
                Ok(value) => value,
                Err(_) => continue,
            };
            let file_type = match child.file_type() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if !file_type.is_dir() {
                continue;
            }
            let id = match child.file_name().into_string() {
                Ok(value) => value,
                Err(_) => continue,
            };
            if is_hidden_name(&id) {
                continue;
            }
            items.entry(id).or_insert_with(|| child.path());
        }
    }
    items.into_iter().collect()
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
    // 逐个脚本源读取字节并按出现顺序排序，执行模式统一由包声明决定。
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
    // 读取所有被模板或样式引用的本地资源；缺失或越界在这里直接报错。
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
    // 统一排序：模板先挂载，样式次之，脚本最后；页面侧按 order 串行应用。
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
