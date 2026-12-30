//! 启动器规则与存储：内置启动器、能力推断、用户覆盖与 `launchers.json` 单写者；平台扫描与启动在 `src-tauri/src/platform/launcher`。

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::CogxError;
use crate::contract::host_api::LauncherUpdateParams;
use crate::contract::{LauncherKind, LauncherSource, LauncherView};
use crate::file::{load_json_or_default, write_json_atomic};

/// 单个启动器的用户覆盖字段：未设置表示沿用扫描或内置默认值。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LauncherOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    args: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    open_directory: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    open_files: Option<Vec<String>>,
}

impl LauncherOverride {
    // 判断本次更新是否至少带一个字段。
    fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.icon.is_none()
            && self.args.is_none()
            && self.open_directory.is_none()
            && self.open_files.is_none()
    }
}

/// 启动器落盘数据：手动添加项、覆盖配置与隐藏的扫描项。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LauncherStoreData {
    #[serde(default)]
    custom: Vec<LauncherView>,
    #[serde(default)]
    overrides: BTreeMap<String, LauncherOverride>,
    #[serde(default)]
    hidden: Vec<String>,
}

/// 启动器存储：只由 CoreRuntime 单线程写入；平台扫描结果作为观察缓存保存在内存。
pub struct LauncherStore {
    path: PathBuf,
    data: LauncherStoreData,
    scanned: Option<Vec<LauncherView>>,
}

impl LauncherStore {
    /// 从磁盘加载启动器配置；文件缺失按空配置处理，损坏时回退默认并返回警告。
    pub fn load(path: PathBuf) -> (Self, Option<String>) {
        let (data, warning) = load_json_or_default::<LauncherStoreData>(&path, "launcher store");
        (
            Self {
                path,
                data,
                scanned: None,
            },
            warning,
        )
    }

    /// 列出全部启动器：内置项、已缓存扫描项与手动项，叠加用户覆盖并过滤隐藏项。
    pub fn list(&self) -> Vec<LauncherView> {
        let mut result: Vec<LauncherView> = Vec::new();
        let scanned = self.scanned.as_deref().unwrap_or(&[]);
        let bases = builtin_launchers()
            .into_iter()
            .chain(scanned.iter().cloned())
            .chain(self.data.custom.iter().cloned());
        for base in bases {
            if self.data.hidden.contains(&base.launcher_id) {
                continue;
            }
            let mut view = base;
            if let Some(patch) = self.data.overrides.get(&view.launcher_id) {
                apply_override(&mut view, patch);
            }
            result.push(view);
        }
        result
    }

    /// 写入一次平台扫描结果并返回合并后的完整列表；仅由显式扫描或按需解析触发。
    pub fn sync_scanned(&mut self, scanned: Vec<LauncherView>) -> Vec<LauncherView> {
        self.scanned = Some(scanned);
        self.list()
    }

    /// 按标识查找单个启动器；只查内置、手动与已缓存扫描项，不触发系统扫描。
    pub fn find(&self, launcher_id: &str) -> Option<LauncherView> {
        let scanned = self.scanned.as_deref().unwrap_or(&[]);
        let bases = builtin_launchers()
            .into_iter()
            .chain(self.data.custom.iter().cloned())
            .chain(scanned.iter().cloned());
        for base in bases {
            if base.launcher_id != launcher_id {
                continue;
            }
            if self.data.hidden.contains(&base.launcher_id) {
                return None;
            }
            let mut view = base;
            if let Some(patch) = self.data.overrides.get(&view.launcher_id) {
                apply_override(&mut view, patch);
            }
            return Some(view);
        }
        None
    }

    /// 手动添加启动器记录：同目标已存在时拒绝；先写盘再更新内存。
    pub fn add(&mut self, record: LauncherView) -> anyhow::Result<LauncherView> {
        let key = normalize_target_key(&record.target);
        for existing in self.list() {
            if normalize_target_key(&existing.target) == key {
                return Err(CogxError::invalid_argument(format!(
                    "launcher already exists: {}",
                    existing.name
                ))
                .into());
            }
        }
        let mut next = self.data.clone();
        next.custom.push(record.clone());
        self.persist(&next)?;
        self.data = next;
        Ok(record)
    }

    /// 合并更新启动器名称、图标、参数与能力；只写入用户覆盖配置并先落盘。
    pub fn update(&mut self, params: &LauncherUpdateParams) -> anyhow::Result<LauncherView> {
        let Some(mut view) = self.find(&params.launcher_id) else {
            return Err(CogxError::not_found(format!(
                "launcher not found: {}",
                params.launcher_id
            ))
            .into());
        };
        let mut patch = LauncherOverride::default();
        if let Some(name) = &params.name {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Err(CogxError::invalid_argument("launcher name must not be empty").into());
            }
            patch.name = Some(trimmed.to_string());
        }
        if let Some(icon) = &params.icon {
            patch.icon = Some(icon.trim().to_string());
        }
        if let Some(args) = &params.args {
            patch.args = Some(args.trim().to_string());
        }
        if let Some(value) = params.open_directory {
            patch.open_directory = Some(value);
        }
        if let Some(values) = &params.open_files {
            patch.open_files = Some(normalize_extensions(values));
        }
        if patch.is_empty() {
            return Err(CogxError::invalid_argument(
                "launcher.update requires at least one field to update",
            )
            .into());
        }
        let mut next = self.data.clone();
        {
            let entry = next
                .overrides
                .entry(params.launcher_id.clone())
                .or_default();
            merge_override(entry, patch);
        }
        self.persist(&next)?;
        self.data = next;
        if let Some(merged_patch) = self.data.overrides.get(&params.launcher_id) {
            apply_override(&mut view, merged_patch);
        }
        Ok(view)
    }

    /// 删除启动器：手动项从自定义列表移除，扫描项加入隐藏列表，内置项拒绝删除。
    pub fn delete(&mut self, launcher_id: &str) -> anyhow::Result<bool> {
        let Some(view) = self.find(launcher_id) else {
            return Ok(false);
        };
        if view.source == LauncherSource::Builtin {
            return Err(CogxError::invalid_argument("builtin launcher cannot be deleted").into());
        }
        let mut next = self.data.clone();
        if view.source == LauncherSource::Manual {
            next.custom.retain(|item| item.launcher_id != launcher_id);
        } else if !next.hidden.iter().any(|item| item == launcher_id) {
            next.hidden.push(launcher_id.to_string());
        }
        next.overrides.remove(launcher_id);
        self.persist(&next)?;
        self.data = next;
        Ok(true)
    }

    // 原子写回启动器配置文件，目录不存在时先创建。
    fn persist(&self, data: &LauncherStoreData) -> anyhow::Result<()> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            cogx_fs::create_dir_all(parent)?;
        }
        write_json_atomic(&self.path, data)?;
        Ok(())
    }
}

/// 内置启动器列表：文件管理器、终端与常见编辑器，跨平台统一标识。
pub fn builtin_launchers() -> Vec<LauncherView> {
    vec![
        builtin("explorer", "文件管理器", "explorer", true, Vec::new()),
        builtin(
            "vscode",
            "Visual Studio Code",
            "code",
            true,
            vec!["*".to_string()],
        ),
        builtin("cursor", "Cursor", "cursor", true, vec!["*".to_string()]),
        builtin(
            "obsidian",
            "Obsidian",
            "obsidian",
            true,
            vec![
                ".md".to_string(),
                ".markdown".to_string(),
                ".txt".to_string(),
                ".canvas".to_string(),
            ],
        ),
        builtin("terminal", "终端", "terminal", true, Vec::new()),
    ]
}

// 构造一条内置启动器记录。
fn builtin(
    launcher_id: &str,
    name: &str,
    target: &str,
    open_directory: bool,
    open_files: Vec<String>,
) -> LauncherView {
    LauncherView {
        launcher_id: launcher_id.to_string(),
        name: name.to_string(),
        icon: None,
        target: target.to_string(),
        args: String::new(),
        source: LauncherSource::Builtin,
        kind: LauncherKind::Builtin,
        open_directory,
        open_files,
        publisher: None,
        version: None,
        install_dir: None,
    }
}

/// 按名称与目标路径推断启动器能力：能否打开目录/工作区与可打开文件后缀。
pub fn infer_capabilities(name: &str, target: &str) -> (bool, Vec<String>) {
    let haystack = format!("{name} {target}").to_lowercase();
    let file_manager_terms = [
        "explorer.exe",
        "资源管理器",
        "文件管理器",
        "finder.app",
        "total commander",
        "directory opus",
        "dolphin",
        "nautilus",
    ];
    for term in file_manager_terms {
        if haystack.contains(term) {
            return (true, Vec::new());
        }
    }
    let code_terms = [
        "visual studio code",
        "vscode",
        "cursor",
        "sublime",
        "notepad",
        "jetbrains",
        "intellij",
        "pycharm",
        "webstorm",
        "goland",
        "zed",
        "atom",
        "neovim",
        "nvim",
        "vim",
        "emacs",
    ];
    for term in code_terms {
        if haystack.contains(term) {
            return (true, vec!["*".to_string()]);
        }
    }
    if haystack.contains("obsidian") {
        return (
            true,
            vec![
                ".md".to_string(),
                ".markdown".to_string(),
                ".txt".to_string(),
                ".canvas".to_string(),
            ],
        );
    }
    let terminal_terms = [
        "terminal",
        "终端",
        "powershell",
        "pwsh",
        "iterm",
        "alacritty",
        "wezterm",
        "konsole",
        "gnome-terminal",
    ];
    for term in terminal_terms {
        if haystack.contains(term) {
            return (true, Vec::new());
        }
    }
    let browser_terms = [
        "chrome",
        "chromium",
        "msedge",
        "microsoft edge",
        "firefox",
        "brave",
        "safari",
        "opera",
        "arc.exe",
    ];
    for term in browser_terms {
        if haystack.contains(term) {
            return (false, vec!["*".to_string()]);
        }
    }
    let image_terms = [
        "photos",
        "照片",
        "preview",
        "irfanview",
        "honeyview",
        "imageglass",
        "看图",
    ];
    for term in image_terms {
        if haystack.contains(term) {
            return (
                false,
                extensions(&[
                    ".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".svg", ".ico",
                ]),
            );
        }
    }
    let video_terms = [
        "vlc",
        "mpv",
        "potplayer",
        "iina",
        "media player",
        "quicktime",
    ];
    for term in video_terms {
        if haystack.contains(term) {
            return (
                false,
                extensions(&[
                    ".mp4", ".mkv", ".mov", ".avi", ".webm", ".mp3", ".flac", ".wav",
                ]),
            );
        }
    }
    let pdf_terms = ["acrobat", "pdf", "preview.app"];
    for term in pdf_terms {
        if haystack.contains(term) {
            return (false, extensions(&[".pdf"]));
        }
    }
    let archive_terms = ["7-zip", "winrar", "bandizip", "peazip", "winzip"];
    for term in archive_terms {
        if haystack.contains(term) {
            return (
                false,
                extensions(&[".zip", ".rar", ".7z", ".tar", ".gz", ".bz2", ".xz"]),
            );
        }
    }
    (false, Vec::new())
}

// 把字符串列表转成后缀向量，供推断表复用。
fn extensions(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

/// 路径比较键：统一小写、反斜杠转正斜杠并去掉尾部斜杠。
pub fn normalize_target_key(text: &str) -> String {
    let mut value = text
        .trim()
        .trim_matches('"')
        .replace('\\', "/")
        .to_lowercase();
    while value.len() > 1 && value.ends_with('/') {
        value.pop();
    }
    value
}

// 把新补丁合并进已有覆盖：只有本次传入的字段才更新。
fn merge_override(target: &mut LauncherOverride, patch: LauncherOverride) {
    if patch.name.is_some() {
        target.name = patch.name;
    }
    if patch.icon.is_some() {
        target.icon = patch.icon;
    }
    if patch.args.is_some() {
        target.args = patch.args;
    }
    if patch.open_directory.is_some() {
        target.open_directory = patch.open_directory;
    }
    if let Some(values) = patch.open_files {
        target.open_files = Some(normalize_extensions(&values));
    }
}

// 把覆盖字段应用到启动器视图。
fn apply_override(view: &mut LauncherView, patch: &LauncherOverride) {
    if let Some(name) = &patch.name {
        view.name = name.clone();
    }
    if let Some(icon) = &patch.icon {
        let trimmed = icon.trim();
        view.icon = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    if let Some(args) = &patch.args {
        view.args = args.clone();
    }
    if let Some(value) = patch.open_directory {
        view.open_directory = value;
    }
    if let Some(values) = &patch.open_files {
        view.open_files = normalize_extensions(values);
    }
}

// 规范化可打开文件后缀：小写、补前导点、去重；出现 `*` 时只保留通配。
pub fn normalize_extensions(values: &[String]) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for raw in values {
        let trimmed = raw.trim().to_lowercase();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "*" || trimmed == ".*" {
            return vec!["*".to_string()];
        }
        let with_dot = if trimmed.starts_with('.') {
            trimmed
        } else {
            format!(".{trimmed}")
        };
        if !result.contains(&with_dot) {
            result.push(with_dot);
        }
    }
    result
}

#[cfg(test)]
mod tests;
