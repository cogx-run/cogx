//! UI 包扫描：扫描内置与全局 UI 目录，解析 `index.html` 的 `#cogx-meta` 与 `#cogx-readme`。
//!
//! UI 包与插件使用同一套元数据字段规则，目录名即 UI 标识 `<source>.<ui-name>`；
//! 内置 UI 放在 `assets/ui/` 下且必须带 `built-in.` 来源前缀，工作区不支持私有 UI。

use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use cogx_fs as fs;

use crate::contract::PluginMeta;
use crate::contract::PluginName;
use crate::contract::PluginReadme;
use crate::contract::SourceId;
use crate::contract::UiView;
use crate::error::CogxError;
use crate::file::is_hidden_name;
use crate::plugin::meta::parse_index_meta;
use crate::plugin::meta::parse_index_readme;

/// UI 包必需的 7 个页面入口文件。
pub const UI_REQUIRED_PAGES: [&str; 7] = [
    "index.html",
    "workspace.html",
    "dock.html",
    "presets.html",
    "file.html",
    "detail.html",
    "dialog.html",
];

/// 扫描到的 UI 包。
#[derive(Debug, Clone, PartialEq)]
pub struct ScannedUi {
    /// UI 标识 `<source>.<ui-name>`。
    pub ui_id: String,
    /// UI 名。
    pub ui_name: PluginName,
    /// 来源标识。
    pub source: SourceId,
    /// UI 根目录。
    pub directory: PathBuf,
    /// 从 `index.html` 解析的元数据。
    pub meta: PluginMeta,
    /// 从 `index.html` 解析的说明书。
    pub readme: Option<PluginReadme>,
    /// 是否随客户端打包的内置 UI。
    pub built_in: bool,
}

impl ScannedUi {
    /// 转成宿主前端看到的 UI 资源。
    pub fn to_view(&self) -> UiView {
        UiView {
            ui_id: self.ui_id.clone(),
            source: self.source.as_str().to_string(),
            title: self.meta.title.clone(),
            version: self.meta.version.clone(),
            author: self.meta.author.clone(),
            description: self.meta.description.clone(),
            keywords: self.meta.keywords.clone(),
        }
    }
}

/// 扫描内置与全局 UI 目录；同一标识按内置优先保留。
pub fn scan_uis(built_in_root: &Path, global_root: &Path) -> Vec<ScannedUi> {
    let mut result: Vec<ScannedUi> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for (root, built_in) in [(built_in_root, true), (global_root, false)] {
        for ui in scan_ui_root(root, built_in) {
            if !seen.contains(&ui.ui_id) {
                seen.push(ui.ui_id.clone());
                result.push(ui);
            }
        }
    }
    result
}

/// 扫描挂载源目录下的 UI 包：目录名即 UI 名，必须含 7 个页面入口；不合规目录忽略。
pub fn scan_mount_uis(root: &Path, source: SourceId) -> Vec<ScannedUi> {
    let mut result: Vec<ScannedUi> = Vec::new();
    let metadata = match fs::symlink_metadata(root) {
        Ok(value) => value,
        Err(_) => return result,
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return result;
    }
    let entries = match fs::read_dir(root) {
        Ok(value) => value,
        Err(_) => return result,
    };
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
        let name = match entry.file_name().to_str() {
            Some(value) => value.to_string(),
            None => continue,
        };
        if is_hidden_name(&name) {
            continue;
        }
        let ui_name = match PluginName::parse(&name) {
            Ok(value) => value,
            Err(_) => continue,
        };
        let directory = entry.path();
        if validate_ui_directory(&directory).is_err() {
            continue;
        }
        let ui_id = format!("{}.{}", source.as_str(), ui_name.as_str());
        let bytes = fs::read(directory.join("index.html")).unwrap_or_default();
        let meta = parse_index_meta(&ui_name, &bytes);
        let readme = parse_index_readme(&bytes);
        result.push(ScannedUi {
            ui_id,
            ui_name,
            source: source.clone(),
            directory,
            meta,
            readme,
            built_in: false,
        });
    }
    result
}

/// 按标识查找 UI。
pub fn find_ui(built_in_root: &Path, global_root: &Path, ui_id: &str) -> Option<ScannedUi> {
    scan_uis(built_in_root, global_root)
        .into_iter()
        .find(|ui| ui.ui_id == ui_id)
}

/// 校验目录下指定文件全部存在且为普通文件（拒绝符号链接）；缺失或类型不符返回错误。
///
/// UI 包校验与内置资源校验共用这一份规则，`label` 用于拼出可读诊断。
pub fn validate_required_files(
    directory: &Path,
    files: &[&str],
    label: &str,
) -> anyhow::Result<()> {
    for file in files {
        let path = directory.join(*file);
        let metadata = fs::symlink_metadata(&path).map_err(|error| {
            CogxError::invalid_argument(format!("{label} missing: {file}: {error}"))
        })?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(CogxError::invalid_argument(format!(
                "{label} is not a regular file: {file}"
            ))
            .into());
        }
    }
    Ok(())
}

/// 校验 UI 目录具备 7 个页面入口；缺失任意一个返回错误。
pub fn validate_ui_directory(directory: &Path) -> anyhow::Result<()> {
    validate_required_files(directory, &UI_REQUIRED_PAGES, "ui page")
}

/// 读取 UI 说明书：来自 `index.html` 的 `#cogx-readme`，缺失返回 None。
pub fn read_ui_readme(directory: &Path) -> Option<PluginReadme> {
    let bytes = fs::read(directory.join("index.html")).ok()?;
    parse_index_readme(&bytes)
}

// 扫描单个 UI 根目录：内置必须 `built-in.<name>`，全局必须 `<source>.<name>`。
fn scan_ui_root(root: &Path, built_in: bool) -> Vec<ScannedUi> {
    let metadata = match fs::symlink_metadata(root) {
        Ok(value) => value,
        Err(error) if error.kind() == ErrorKind::NotFound => return Vec::new(),
        Err(_) => return Vec::new(),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Vec::new();
    }
    let entries = match fs::read_dir(root) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let mut result: Vec<ScannedUi> = Vec::new();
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
        let name = match entry.file_name().to_str() {
            Some(value) => value.to_string(),
            None => continue,
        };
        if is_hidden_name(&name) {
            continue;
        }
        let (source, ui_name) = match parse_ui_scope_name(&name, built_in) {
            Some(value) => value,
            None => continue,
        };
        let directory = entry.path();
        let ui_id = format!("{}.{}", source.as_str(), ui_name.as_str());
        let bytes = fs::read(directory.join("index.html")).unwrap_or_default();
        let meta = parse_index_meta(&ui_name, &bytes);
        let readme = parse_index_readme(&bytes);
        result.push(ScannedUi {
            ui_id,
            ui_name,
            source,
            directory,
            meta,
            readme,
            built_in,
        });
    }
    result
}

// 解析 UI 目录名：内置只接受 `built-in.<ui-name>`，全局接受任意合法来源前缀。
fn parse_ui_scope_name(name: &str, built_in: bool) -> Option<(SourceId, PluginName)> {
    let (source_text, ui_name_text) = name.split_once('.')?;
    if ui_name_text.contains('.') {
        return None;
    }
    let source = SourceId::parse(source_text).ok()?;
    if built_in && !source.is_built_in() {
        return None;
    }
    let ui_name = PluginName::parse(ui_name_text).ok()?;
    Some((source, ui_name))
}
