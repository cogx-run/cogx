//! 导入候选扫描：在暂存会话的 `content/` 或单 HTML 文件里找出待导入插件。
//!
//! 深度固定为根目录与一级子目录（0–1）：根含 `index.html` 时根目录算一个插件，
//! 否则扫描一级子目录中含 `index.html` 的目录；含保留项 `__plugin_api` 的目录整目录拒绝。

use cogx_fs as fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use crate::error::CogxError;
use crate::plugin::child_directories;
use crate::plugin::has_index_entry;
use crate::plugin::has_reserved_entry;

use super::session::ImportKind;

/// 候选插件的磁盘形态：普通目录或单个 HTML 文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateSource {
    /// 目录形态，整个目录复制到目标插件目录。
    Directory(PathBuf),
    /// 单个 HTML 文件，导入时落成目标目录的 `index.html`。
    SingleHtml(PathBuf),
}

/// 一个待导入候选：扫描出的原始名字、单 HTML 标题与内容位置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportCandidate {
    /// 原始名字：目录名、包名、文件名或标题，尚未清洗。
    pub original_name: String,
    /// 单 HTML 候选从内容解析出的标题；目录候选为空。
    pub title: Option<String>,
    /// 内容位置。
    pub source: CandidateSource,
}

/// 扫描结果：候选清单与失败判定所需的计数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanResult {
    /// 通过校验的候选插件。
    pub candidates: Vec<ImportCandidate>,
    /// 见过含 `index.html` 的目录数量（含被保留项拒绝的）。
    pub index_dir_count: usize,
    /// 是否出现因 `__plugin_api` 被整体拒绝的插件目录。
    pub reserved_rejected: bool,
}

impl ScanResult {
    /// 扫描为空时给调用方一个能区分原因的错误说明。
    pub fn empty_reason(&self) -> &'static str {
        if self.index_dir_count == 0 {
            "no index.html detected"
        } else {
            "plugin directory contains reserved __plugin_api"
        }
    }
}

/// 按会话类型扫描候选插件：HTML 直接成候选，zip 与目录共用 `content/` 扫描。
pub fn scan_session_candidates(
    kind: ImportKind,
    source_name: &str,
    content_dir: &Path,
    raw_html_path: Option<&Path>,
) -> anyhow::Result<ScanResult> {
    match kind {
        ImportKind::Html => {
            let Some(html_path) = raw_html_path else {
                return Err(CogxError::internal("missing staged html file path").into());
            };
            let metadata = match fs::symlink_metadata(html_path) {
                Ok(value) => value,
                Err(error) if error.kind() == ErrorKind::NotFound => {
                    return Err(CogxError::not_found("staged html file is missing").into());
                }
                Err(error) => {
                    return Err(CogxError::internal(format!(
                        "failed to inspect staged html file: {error}"
                    ))
                    .into());
                }
            };
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                return Err(
                    CogxError::invalid_argument("staged html path is not a regular file").into(),
                );
            }
            let stripped_html = strip_extension_case_insensitive(source_name, "html");
            let file_name = strip_extension_case_insensitive(&stripped_html, "htm");
            let title = html_title(html_path);
            // 单 HTML 优先用内容里的标题作为候选名；没有标题时退回文件名去后缀，保证默认目录名可读。
            let original_name = title.clone().unwrap_or(file_name);
            let candidate = ImportCandidate {
                original_name,
                title,
                source: CandidateSource::SingleHtml(html_path.to_path_buf()),
            };
            Ok(ScanResult {
                candidates: vec![candidate],
                index_dir_count: 1,
                reserved_rejected: false,
            })
        }
        ImportKind::Zip => {
            let root_name = strip_extension_case_insensitive(source_name, "zip");
            scan_content_dir(content_dir, &root_name)
        }
        ImportKind::Directory => scan_content_dir(content_dir, source_name),
    }
}

// 扫描 content 根与一级子目录：根含入口时根即插件，否则收集一级子目录里的入口。
fn scan_content_dir(content_dir: &Path, root_name: &str) -> anyhow::Result<ScanResult> {
    let metadata = match fs::symlink_metadata(content_dir) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(CogxError::not_found("staged content directory is missing").into());
        }
        Err(error) => {
            return Err(CogxError::internal(format!(
                "failed to inspect staged content directory: {error}"
            ))
            .into());
        }
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(CogxError::invalid_argument("staged content path is not a directory").into());
    }
    let mut result = ScanResult {
        candidates: Vec::new(),
        index_dir_count: 0,
        reserved_rejected: false,
    };
    if has_index_entry(content_dir) {
        result.index_dir_count += 1;
        if has_reserved_entry(content_dir) {
            result.reserved_rejected = true;
            return Ok(result);
        }
        result.candidates.push(ImportCandidate {
            original_name: root_name.to_string(),
            title: None,
            source: CandidateSource::Directory(content_dir.to_path_buf()),
        });
        return Ok(result);
    }
    for path in child_directories(content_dir) {
        if !has_index_entry(&path) {
            continue;
        }
        let Some(name) = path
            .file_name()
            .and_then(|value| value.to_str())
            .map(|value| value.to_string())
        else {
            continue;
        };
        result.index_dir_count += 1;
        if has_reserved_entry(&path) {
            result.reserved_rejected = true;
            continue;
        }
        result.candidates.push(ImportCandidate {
            original_name: name,
            title: None,
            source: CandidateSource::Directory(path),
        });
    }
    Ok(result)
}

// 读取单 HTML 候选的显式标题：优先 #cogx-meta.title 与 <title>；未声明时返回 None。
fn html_title(html_path: &Path) -> Option<String> {
    let placeholder = crate::contract::PluginName::parse("cogx-plugin").ok()?;
    let bytes = fs::read(html_path).ok()?;
    let meta = crate::plugin::meta::parse_index_meta(&placeholder, &bytes);
    let title = meta.title.trim();
    if title.is_empty() || title == placeholder.as_str() {
        return None;
    }
    Some(title.to_string())
}

// 大小写不敏感地去掉已知扩展名；名字与扩展名相同长度时保留原值，交给清洗兜底。
fn strip_extension_case_insensitive(name: &str, extension: &str) -> String {
    let suffix = format!(".{extension}");
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(&suffix) && name.len() > suffix.len() {
        return name[..name.len() - suffix.len()].to_string();
    }
    name.to_string()
}
