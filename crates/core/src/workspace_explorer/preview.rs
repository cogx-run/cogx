//! 工作区路径边界解析与只读文件预览：图片、音视频转 data URL，文本按 UTF-8 返回。

use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use base64::Engine;
use cogx_fs as fs;

use crate::contract::WorkspaceFilePreviewKind;
use crate::contract::WorkspaceFilePreviewResult;
use crate::error::CogxError;
use crate::file::resolve_within_root;
use crate::file::validate_explorer_relative_path;

/// 只读预览允许的最大文件字节数：2 MB。
pub const MAX_PREVIEW_FILE_BYTES: u64 = 2 * 1024 * 1024;
/// 音视频预览允许的最大文件字节数：16 MB。
pub const MAX_PREVIEW_MEDIA_BYTES: u64 = 16 * 1024 * 1024;

/// 图片扩展名与 MIME 类型映射。
const IMAGE_TYPES: [(&str, &str); 9] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("bmp", "image/bmp"),
    ("ico", "image/x-icon"),
    ("svg", "image/svg+xml"),
    ("avif", "image/avif"),
];

/// 音频扩展名与 MIME 类型映射。
const AUDIO_TYPES: [(&str, &str); 6] = [
    ("mp3", "audio/mpeg"),
    ("wav", "audio/wav"),
    ("ogg", "audio/ogg"),
    ("m4a", "audio/mp4"),
    ("flac", "audio/flac"),
    ("aac", "audio/aac"),
];

/// 视频扩展名与 MIME 类型映射。
const VIDEO_TYPES: [(&str, &str); 4] = [
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
    ("ogv", "video/ogg"),
    ("mov", "video/quicktime"),
];

/// 校验并解析工作区内的相对路径：返回规范根下的绝对路径、规范化相对路径与目标大小。
///
/// `require_file` 为真时拒绝目录；宿主与核心的预览、打开与查找共用这一套边界校验。
pub fn resolve_workspace_entry(
    root: &Path,
    relative: &str,
    require_file: bool,
) -> anyhow::Result<(PathBuf, String, u64)> {
    let validated = validate_explorer_relative_path(relative)?;
    let canonical_root = fs::canonicalize(root).map_err(|error| {
        CogxError::internal(format!("failed to resolve workspace root: {error}"))
    })?;
    let resolved = resolve_within_root(&canonical_root, &validated)?;
    let metadata = match fs::metadata(&resolved) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(CogxError::not_found("workspace file not found").into());
        }
        Err(error) => {
            return Err(
                CogxError::internal(format!("failed to inspect workspace file: {error}")).into(),
            );
        }
    };
    if require_file && !metadata.is_file() {
        return Err(CogxError::invalid_argument("workspace path is not a file").into());
    }
    Ok((resolved, validated, metadata.len()))
}

// 校验并解析工作区文件：返回规范根下的绝对路径、规范化相对路径与文件大小。
fn resolve_workspace_file(root: &Path, relative: &str) -> anyhow::Result<(PathBuf, String, u64)> {
    resolve_workspace_entry(root, relative, true)
}

/// 仅校验工作区文件并返回占位预览（不读取内容），供关闭内置预览的规则使用。
pub fn unsupported_workspace_preview(
    root: &Path,
    relative: &str,
) -> anyhow::Result<WorkspaceFilePreviewResult> {
    let (_, _, size) = resolve_workspace_file(root, relative)?;
    Ok(WorkspaceFilePreviewResult {
        kind: WorkspaceFilePreviewKind::Unsupported,
        content: String::new(),
        size,
        openers: Vec::new(),
    })
}

/// 读取工作区文件预览：图片与音视频转 data URL，文本按 UTF-8 返回，其余或超大文件返回占位类型。
pub fn read_workspace_preview(
    root: &Path,
    relative: &str,
) -> anyhow::Result<WorkspaceFilePreviewResult> {
    let (resolved, validated, size) = resolve_workspace_file(root, relative)?;
    let media = media_type_for_path(&validated);
    let limit = if media.is_some() {
        MAX_PREVIEW_MEDIA_BYTES
    } else {
        MAX_PREVIEW_FILE_BYTES
    };
    if size > limit {
        return Ok(WorkspaceFilePreviewResult {
            kind: WorkspaceFilePreviewKind::Unsupported,
            content: String::new(),
            size,
            openers: Vec::new(),
        });
    }
    let bytes = fs::read(&resolved).map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            anyhow::Error::from(CogxError::not_found("workspace file not found"))
        } else {
            anyhow::Error::from(CogxError::internal(format!(
                "failed to read workspace file: {error}"
            )))
        }
    })?;
    if let Some((kind, mime)) = media {
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        return Ok(WorkspaceFilePreviewResult {
            kind,
            content: format!("data:{mime};base64,{encoded}"),
            size,
            openers: Vec::new(),
        });
    }
    match String::from_utf8(bytes) {
        Ok(text) => {
            let kind = if is_html_path(&validated) {
                WorkspaceFilePreviewKind::Html
            } else {
                WorkspaceFilePreviewKind::Text
            };
            Ok(WorkspaceFilePreviewResult {
                kind,
                content: text,
                size,
                openers: Vec::new(),
            })
        }
        Err(_) => Ok(WorkspaceFilePreviewResult {
            kind: WorkspaceFilePreviewKind::Unsupported,
            content: String::new(),
            size,
            openers: Vec::new(),
        }),
    }
}

// 按扩展名判断是否为 HTML 文件（.html / .htm）。
fn is_html_path(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let Some((_, extension)) = name.rsplit_once('.') else {
        return false;
    };
    matches!(extension.to_ascii_lowercase().as_str(), "html" | "htm")
}

// 按扩展名判断图片、音频或视频类型；非媒体返回 None。
fn media_type_for_path(path: &str) -> Option<(WorkspaceFilePreviewKind, &'static str)> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name.rsplit_once('.')?.1.to_ascii_lowercase();
    for (ext, mime) in IMAGE_TYPES {
        if ext == extension {
            return Some((WorkspaceFilePreviewKind::Image, mime));
        }
    }
    for (ext, mime) in AUDIO_TYPES {
        if ext == extension {
            return Some((WorkspaceFilePreviewKind::Audio, mime));
        }
    }
    for (ext, mime) in VIDEO_TYPES {
        if ext == extension {
            return Some((WorkspaceFilePreviewKind::Video, mime));
        }
    }
    None
}
