//! 主题扫描：按作用域扫描主题目录，读取 `meta.json` 并校验声明的 CSS 与说明书文件。

use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;

use cogx_fs as fs;

use crate::contract::PluginName;
use crate::contract::SourceId;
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
    /// 是否允许删除：内置主题只读，其余允许删除。
    pub fn removable(&self) -> bool {
        self.scope != ThemeScope::BuiltIn
    }

    /// 转成宿主前端视图。
    pub fn to_view(&self) -> ThemeView {
        ThemeView {
            theme_id: self.theme_id.clone(),
            theme_name: self.theme_name.as_str().to_string(),
            source: self.source.as_str().to_string(),
            title: self.meta.title.clone(),
            version: self.meta.version.clone(),
            author: self.meta.author.clone(),
            description: self.meta.description.clone(),
            keywords: self.meta.keywords.clone(),
            ui: self.meta.ui.clone(),
            built_in: self.scope == ThemeScope::BuiltIn,
            removable: self.removable(),
        }
    }
}

/// 扫描多个主题根目录；按内置、全局、工作区的顺序收集，同一标识保留先到者。
pub fn scan_themes(
    built_in_root: &Path,
    global_root: &Path,
    workspace_root: Option<&Path>,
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
    if let Some(root) = workspace_root {
        for theme in scan_theme_root(root, ThemeScope::Workspace) {
            if !seen.contains(&theme.theme_id) {
                seen.push(theme.theme_id.clone());
                result.push(theme);
            }
        }
    }
    result.sort_by(|left, right| left.theme_id.cmp(&right.theme_id));
    result
}

/// 在指定作用域根目录扫描主题；非法目录、缺失或非法 `meta.json` 一律忽略。
pub fn scan_theme_root(root: &Path, scope: ThemeScope) -> Vec<ScannedTheme> {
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
    let mut themes: Vec<ScannedTheme> = Vec::new();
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
        let (source, theme_name) = match parse_scope_name(&name, scope) {
            Some(value) => value,
            None => continue,
        };
        let directory = entry.path();
        if let Some(theme) = load_theme(&directory, source, theme_name, scope) {
            themes.push(theme);
        }
    }
    themes.sort_by(|left, right| left.theme_id.cmp(&right.theme_id));
    themes
}

/// 按主题标识查找主题：工作区私有优先，其次全局，最后内置。
pub fn find_theme(
    built_in_root: &Path,
    global_root: &Path,
    workspace_root: Option<&Path>,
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
    scan_themes(built_in_root, global_root, workspace_root)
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
    }
}

// 读取并校验主题包：meta.json 必须存在，声明文件必须真实存在且 CSS 通过校验。
fn load_theme(
    directory: &Path,
    source: SourceId,
    theme_name: PluginName,
    scope: ThemeScope,
) -> Option<ScannedTheme> {
    let metadata = fs::symlink_metadata(directory).ok()?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return None;
    }
    let raw = fs::read(directory.join("meta.json")).ok()?;
    let meta = parse_theme_meta(theme_name.as_str(), &raw).ok()?;
    if validate_declared_files(directory, &meta).is_err() {
        return None;
    }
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
