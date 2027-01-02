//! 发布候选扫描：只读字段、校验问题、源码行号提示与规范化 zip 打包。

use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

use cogx_fs as fs;

use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkshopPublishCandidate;
use crate::contract::WorkshopPublishLineHints;
use crate::contract::WorkshopPublishProblem;
use crate::contract::WorkspaceId;
use crate::error::CogxError;
use crate::file::is_hidden_name;
use crate::file::path_to_text;
use crate::plugin::RESERVED_API_SEGMENT;
use crate::plugin::ScannedPlugin;
use crate::source_manifest::is_valid_semver;

/// 权限用途未填写时的兜底说明。
const REASON_FALLBACK: &str = "未填写用途";
/// 发布校验问题代码：标题缺失。
const PROBLEM_MISSING_TITLE: &str = "missing_title";
/// 发布校验问题代码：版本不合 SemVer。
const PROBLEM_INVALID_VERSION: &str = "invalid_version";

/// 扫描 `index.html` 内 `#cogx-meta` 各字段所在行（1 起），供 UI 告知用户到源码对应行修改。
fn index_line_hints(directory: &Path) -> WorkshopPublishLineHints {
    let mut hints = WorkshopPublishLineHints::default();
    let Ok(text) = fs::read_to_string(directory.join("index.html")) else {
        return hints;
    };
    let mut in_meta = false;
    for (index, line) in text.lines().enumerate() {
        if !in_meta {
            if line.contains("<script") && line.contains("cogx-meta") {
                in_meta = true;
            } else {
                continue;
            }
        }
        let number = (index + 1) as u32;
        if hints.title.is_none() && line.contains("\"title\"") {
            hints.title = Some(number);
        }
        if hints.version.is_none() && line.contains("\"version\"") {
            hints.version = Some(number);
        }
        if hints.description.is_none() && line.contains("\"description\"") {
            hints.description = Some(number);
        }
        if hints.author.is_none() && line.contains("\"author\"") {
            hints.author = Some(number);
        }
        if hints.keywords.is_none() && line.contains("\"keywords\"") {
            hints.keywords = Some(number);
        }
        if hints.icon.is_none() && line.contains("\"icon\"") {
            hints.icon = Some(number);
        }
        if line.contains("</script>") {
            break;
        }
    }
    hints
}

/// 汇总插件声明权限的只读摘要行，供发布页展示。
fn permission_lines(meta: &crate::contract::PluginMeta) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for item in &meta.permissions.network {
        let reason = item.reason.as_deref().unwrap_or(REASON_FALLBACK);
        lines.push(format!("network · {} · {reason}", item.host));
    }
    for item in &meta.permissions.workspace {
        let reason = item.reason.as_deref().unwrap_or(REASON_FALLBACK);
        lines.push(format!("workspace · {} · {reason}", item.access));
    }
    if let Some(item) = &meta.permissions.csp.static_assets {
        let reason = item.reason.as_deref().unwrap_or(REASON_FALLBACK);
        lines.push(format!("csp.static · {reason}"));
    }
    lines
}

/// 由扫描信息构建发布候选视图：只读字段、行号与校验问题。
pub(crate) fn build_publish_candidate(
    workspace_id: Option<WorkspaceId>,
    plugin_id: PluginId,
    source_id: SourceId,
    source_title: String,
    scanned: &ScannedPlugin,
) -> WorkshopPublishCandidate {
    let meta = &scanned.meta;
    let lines = index_line_hints(&scanned.directory);
    let mut problems: Vec<WorkshopPublishProblem> = Vec::new();
    if meta.title.trim().is_empty() {
        problems.push(WorkshopPublishProblem {
            field: "title".to_string(),
            code: PROBLEM_MISSING_TITLE.to_string(),
            line: lines.title,
        });
    }
    if !is_valid_semver(&meta.version) {
        problems.push(WorkshopPublishProblem {
            field: "version".to_string(),
            code: PROBLEM_INVALID_VERSION.to_string(),
            line: lines.version,
        });
    }
    let publishable = problems.is_empty();
    WorkshopPublishCandidate {
        workspace_id,
        plugin_id,
        plugin_name: scanned.plugin_name.clone(),
        code_directory: path_to_text(&scanned.directory).unwrap_or_default(),
        source_id,
        source_title,
        title: meta.title.clone(),
        version: meta.version.clone(),
        description: meta.description.clone(),
        author: meta.author.clone(),
        keywords: meta.keywords.clone(),
        icon: meta.icon.clone(),
        permission_lines: permission_lines(meta),
        lines,
        problems,
        publishable,
    }
}

// 目录遍历：收集插件目录内全部文件与目录，跳过隐藏项与保留项，拒绝符号链接。
fn collect_zip_entries(
    root: &Path,
    current: &Path,
    relative: &str,
    entries: &mut Vec<(String, PathBuf, bool)>,
) -> anyhow::Result<()> {
    let read_dir = fs::read_dir(current)?;
    let mut children: Vec<fs::DirEntry> = Vec::new();
    for entry in read_dir {
        let entry = entry?;
        children.push(entry);
    }
    children.sort_by_key(|entry| entry.file_name());
    for entry in children {
        let file_name = match entry.file_name().into_string() {
            Ok(value) => value,
            Err(_) => {
                return Err(CogxError::invalid_argument("插件文件名必须为 UTF-8").into());
            }
        };
        if is_hidden_name(&file_name) {
            continue;
        }
        if file_name == RESERVED_API_SEGMENT {
            return Err(
                CogxError::invalid_argument("插件目录中不能包含保留路径 __plugin_api").into(),
            );
        }
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            return Err(CogxError::invalid_argument(format!(
                "插件目录中不能包含符号链接：{relative}{file_name}"
            ))
            .into());
        }
        let next_relative = if relative.is_empty() {
            file_name.clone()
        } else {
            format!("{relative}/{file_name}")
        };
        let path = entry.path();
        if file_type.is_dir() {
            entries.push((next_relative.clone(), path.clone(), true));
            collect_zip_entries(root, &path, &next_relative, entries)?;
        } else if file_type.is_file() {
            entries.push((next_relative, path, false));
        }
    }
    let _ = root;
    Ok(())
}

// 打包插件为顶层 `<插件名>/` 的规范化 zip；写盘后返回文件字节数。
pub(crate) fn build_plugin_zip(
    directory: &Path,
    plugin_name: &PluginName,
    zip_path: &Path,
) -> anyhow::Result<u64> {
    let mut entries: Vec<(String, PathBuf, bool)> = Vec::new();
    collect_zip_entries(directory, directory, "", &mut entries)?;
    let file = fs::File::create(zip_path)?;
    let mut writer = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default();
    let prefix = format!("{}/", plugin_name.as_str());
    for (relative, path, is_dir) in entries {
        let name = format!("{prefix}{relative}");
        if is_dir {
            writer.add_directory(format!("{name}/"), options)?;
            continue;
        }
        writer.start_file(name, options)?;
        let mut input = fs::File::open(&path)?;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = input.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            writer.write_all(&buffer[..read])?;
        }
    }
    writer.finish()?;
    let metadata = fs::metadata(zip_path)?;
    Ok(metadata.len())
}
