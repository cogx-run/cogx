//! 主题扫描：按作用域扫描主题目录，读取 `meta.json` 并校验声明的 CSS 与说明书文件。

use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use cogx_fs as fs;

use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::ThemePreviewView;
use crate::contract::ThemeView;
use crate::error::CogxError;
use crate::file::is_hidden_name;

use super::css::validate_theme_css;
use super::meta::ThemeMeta;
use super::meta::parse_theme_id;
use super::meta::parse_theme_meta;

/// 主题所在作用域。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeScope {
    /// 随客户端打包的只读主题。
    BuiltIn,
    /// 全局安装的主题。
    Global,
    /// 工作区私有主题。
    Workspace,
    /// 挂载源提供的只读主题。
    Mount,
}

/// 扫描到的主题包。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedTheme {
    /// 主题标识 `<source>.<theme-name>`。
    pub theme_id: String,
    /// 主题名。
    pub theme_name: PluginName,
    /// 来源标识。
    pub source: SourceId,
    /// 主题根目录。
    pub directory: PathBuf,
    /// 解析并校验后的元数据。
    pub meta: ThemeMeta,
    /// 所在作用域。
    pub scope: ThemeScope,
}

impl ScannedTheme {
    /// 用已解析或缓存的预览色阶组装主题资源。
    pub fn to_view_with_preview(&self, preview: ThemePreviewView) -> ThemeView {
        ThemeView {
            theme_id: self.theme_id.clone(),
            source: self.source.as_str().to_string(),
            title: self.meta.title.clone(),
            version: self.meta.version.clone(),
            author: self.meta.author.clone(),
            description: self.meta.description.clone(),
            keywords: self.meta.keywords.clone(),
            ui: self.meta.ui.clone(),
            preview,
        }
    }
}

/// 扫描多个主题根目录；按内置、全局、挂载源、工作区的顺序收集，同一标识保留先到者。
pub fn scan_themes(
    built_in_root: &Path,
    global_root: &Path,
    workspace_root: Option<&Path>,
    mount_roots: &[(SourceId, PathBuf)],
) -> Vec<ScannedTheme> {
    let mut result: Vec<ScannedTheme> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for (root, scope) in [
        (built_in_root, ThemeScope::BuiltIn),
        (global_root, ThemeScope::Global),
    ] {
        for theme in scan_theme_root(root, scope) {
            if !seen.contains(&theme.theme_id) {
                seen.push(theme.theme_id.clone());
                result.push(theme);
            }
        }
    }
    for (source, root) in mount_roots {
        for theme in scan_mount_themes(root, source.clone()) {
            if !seen.contains(&theme.theme_id) {
                seen.push(theme.theme_id.clone());
                result.push(theme);
            }
        }
    }
    if let Some(root) = workspace_root {
        for theme in scan_theme_root(root, ThemeScope::Workspace) {
            if !seen.contains(&theme.theme_id) {
                seen.push(theme.theme_id.clone());
                result.push(theme);
            }
        }
    }
    result
}

/// 在指定作用域根目录扫描主题；非法目录、缺失或非法 `meta.json` 一律忽略。
pub fn scan_theme_root(root: &Path, scope: ThemeScope) -> Vec<ScannedTheme> {
    let mut themes: Vec<ScannedTheme> = Vec::new();
    for (name, directory) in list_theme_dirs(root) {
        let (source, theme_name) = match parse_scope_name(&name, scope) {
            Some(value) => value,
            None => continue,
        };
        if let Some(theme) = load_theme(&directory, source, theme_name, scope) {
            themes.push(theme);
        }
    }
    themes
}

/// 扫描挂载源目录下的主题：目录名即主题名，来源取挂载源标识；不合规目录忽略。
pub fn scan_mount_themes(root: &Path, source: SourceId) -> Vec<ScannedTheme> {
    let mut themes: Vec<ScannedTheme> = Vec::new();
    for (name, directory) in list_theme_dirs(root) {
        let theme_name = match PluginName::parse(&name) {
            Ok(value) => value,
            Err(_) => continue,
        };
        if let Some(theme) = load_theme(&directory, source.clone(), theme_name, ThemeScope::Mount) {
            themes.push(theme);
        }
    }
    themes
}

// 列出主题根下的可见子目录；根目录不存在、不是真实目录或读取失败时返回空列表。
fn list_theme_dirs(root: &Path) -> Vec<(String, PathBuf)> {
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
    let mut directories: Vec<(String, PathBuf)> = Vec::new();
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
        directories.push((name, entry.path()));
    }
    directories
}

/// 按主题标识查找主题：工作区私有优先，其次全局、挂载源，最后内置。
pub fn find_theme(
    built_in_root: &Path,
    global_root: &Path,
    workspace_root: Option<&Path>,
    mount_roots: &[(SourceId, PathBuf)],
    theme_id: &str,
) -> Option<ScannedTheme> {
    let (source, theme_name) = parse_theme_id(theme_id).ok()?;
    let mut roots: Vec<(PathBuf, String, ThemeScope)> = Vec::new();
    if source.is_local() {
        if let Some(root) = workspace_root {
            roots.push((
                root.to_path_buf(),
                theme_name.as_str().to_string(),
                ThemeScope::Workspace,
            ));
        }
    } else if source.is_built_in() {
        roots.push((
            built_in_root.to_path_buf(),
            theme_id.to_string(),
            ThemeScope::BuiltIn,
        ));
    } else if source.is_mount() {
        for (mount_source, root) in mount_roots {
            if mount_source == &source {
                roots.push((
                    root.clone(),
                    theme_name.as_str().to_string(),
                    ThemeScope::Mount,
                ));
            }
        }
    } else {
        roots.push((
            global_root.to_path_buf(),
            theme_id.to_string(),
            ThemeScope::Global,
        ));
    }
    // 全局来源也可能与内置同名；按声明来源定位，找不到时再兜底扫描全部根。
    for (root, dir_name, scope) in roots {
        let directory = root.join(dir_name);
        if let Some(theme) = load_theme(&directory, source.clone(), theme_name.clone(), scope) {
            return Some(theme);
        }
    }
    scan_themes(built_in_root, global_root, workspace_root, mount_roots)
        .into_iter()
        .find(|theme| theme.theme_id == theme_id)
}

/// 校验主题标识文本：只接受 `<source>.<theme-name>`。
pub fn validate_theme_id(value: &str) -> anyhow::Result<()> {
    parse_theme_id(value)?;
    Ok(())
}

// 按作用域解析目录名：内置与全局必须带来源前缀，工作区私有只写主题名并隐式补 local。
fn parse_scope_name(name: &str, scope: ThemeScope) -> Option<(SourceId, PluginName)> {
    match scope {
        ThemeScope::BuiltIn => {
            let (source, theme_name) = parse_theme_id(name).ok()?;
            if !source.is_built_in() {
                return None;
            }
            Some((source, theme_name))
        }
        ThemeScope::Global => parse_theme_id(name).ok(),
        ThemeScope::Workspace => {
            let theme_name = PluginName::parse(name).ok()?;
            Some((SourceId::local(), theme_name))
        }
        // 挂载源主题来源由挂载源标识决定，不走目录名前缀解析。
        ThemeScope::Mount => None,
    }
}

// 读取并校验主题包：meta.json 必须存在，声明文件必须真实存在且 CSS 通过校验。
fn load_theme(
    directory: &Path,
    source: SourceId,
    theme_name: PluginName,
    scope: ThemeScope,
) -> Option<ScannedTheme> {
    let meta = inspect_theme_directory(directory, theme_name.as_str())?;
    let theme_id = format!("{}.{}", source.as_str(), theme_name.as_str());
    Some(ScannedTheme {
        theme_id,
        theme_name,
        source,
        directory: directory.to_path_buf(),
        meta,
        scope,
    })
}

/// 检查目录是否是合法主题包：必须含可解析 `meta.json`，且声明文件与 CSS 校验通过。
///
/// 用于源码导入扫描主题候选；不合法目录返回 `None`，由调用方按规则忽略。
pub fn inspect_theme_directory(directory: &Path, fallback_name: &str) -> Option<ThemeMeta> {
    let metadata = fs::symlink_metadata(directory).ok()?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return None;
    }
    let raw = fs::read(directory.join("meta.json")).ok()?;
    let meta = parse_theme_meta(fallback_name, &raw).ok()?;
    if validate_declared_files(directory, &meta).is_err() {
        return None;
    }
    Some(meta)
}

// 校验 meta 声明的 CSS 与说明书文件都存在，并逐个检查 CSS 文本。
fn validate_declared_files(directory: &Path, meta: &ThemeMeta) -> anyhow::Result<()> {
    let style = &meta.style;
    for group in [
        &style.common,
        &style.control,
        &style.workspace,
        &style.dock,
        &style.presets,
        &style.dialog,
        &style.plugin,
    ] {
        for path in group {
            validate_css_file(directory, path)?;
        }
    }
    if let Some(path) = &style.navbar {
        validate_css_file(directory, path)?;
    }
    if let Some(readme) = &meta.readme {
        let normalized = readme.strip_prefix("./").unwrap_or(readme);
        let resolved = directory.join(normalized);
        let metadata = fs::symlink_metadata(&resolved).map_err(|error| {
            CogxError::invalid_argument(format!("theme readme missing: {readme}: {error}"))
        })?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(CogxError::invalid_argument(format!(
                "theme readme is not a regular file: {readme}"
            ))
            .into());
        }
    }
    Ok(())
}

// 读取主题内单个 CSS 文件并校验；路径越界或缺失直接报错。
fn validate_css_file(directory: &Path, relative: &str) -> anyhow::Result<()> {
    let normalized = relative.strip_prefix("./").unwrap_or(relative);
    let resolved = directory.join(normalized);
    let metadata = fs::symlink_metadata(&resolved).map_err(|error| {
        CogxError::invalid_argument(format!("theme css missing: {relative}: {error}"))
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(CogxError::invalid_argument(format!(
            "theme css is not a regular file: {relative}"
        ))
        .into());
    }
    let bytes = fs::read(&resolved)?;
    let text = String::from_utf8_lossy(&bytes);
    validate_theme_css(&text)
}
