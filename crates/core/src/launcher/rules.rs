//! 程序启动器纯规则：内置项定义、能力推断、目标归一化与扫描结果合并；不持有状态，供 `LauncherStore` 与平台扫描复用。

use std::collections::BTreeMap;

use crate::contract::{LauncherKind, LauncherSource, LauncherView};

use super::StoredLauncher;

/// 合并两条同目标启动器记录：来源追加去重，后续条目补齐缺失的元信息与能力。
pub fn merge_launcher(existing: &mut LauncherView, incoming: LauncherView) {
    append_sources(existing, &incoming.sources);
    if existing.publisher.is_none() {
        existing.publisher = incoming.publisher;
    }
    if existing.version.is_none() {
        existing.version = incoming.version;
    }
    if existing.install_dir.is_none() {
        existing.install_dir = incoming.install_dir;
    }
    if existing.icon.is_none() {
        existing.icon = incoming.icon;
    }
    existing.open_directory = existing.open_directory || incoming.open_directory;
    merge_open_files(existing, &incoming.open_files);
}

/// 合并同一次扫描里的重复程序：按目标路径归一化键合并为一条，来源追加去重，后续条目补齐缺失的元信息与能力。
pub fn merge_scanned(launchers: Vec<LauncherView>) -> Vec<LauncherView> {
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    let mut result: Vec<LauncherView> = Vec::with_capacity(launchers.len());
    for item in launchers {
        let key = normalize_target_key(&item.target);
        if let Some(&position) = index.get(&key) {
            merge_launcher(&mut result[position], item);
            continue;
        }
        index.insert(key, result.len());
        result.push(item);
    }
    result
}

// 追加来源并去重。
fn append_sources(existing: &mut LauncherView, sources: &[LauncherSource]) {
    for source in sources {
        if !existing.sources.contains(source) {
            existing.sources.push(*source);
        }
    }
}

// 合并可打开文件后缀：任一方为通配则归为通配，否则取并集。
fn merge_open_files(existing: &mut LauncherView, incoming: &[String]) {
    if existing.open_files.iter().any(|value| value == "*") {
        return;
    }
    if incoming.iter().any(|value| value == "*") {
        existing.open_files = vec!["*".to_string()];
        return;
    }
    for extension in incoming {
        if !existing.open_files.contains(extension) {
            existing.open_files.push(extension.clone());
        }
    }
}

// 加载自愈：把落盘数据里同标识的重复扫描记录合并为一条（来源追加、隐藏状态合并），返回结果与是否变化。
pub(super) fn heal_scanned(entries: Vec<StoredLauncher>) -> (Vec<StoredLauncher>, bool) {
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    let mut result: Vec<StoredLauncher> = Vec::with_capacity(entries.len());
    let mut changed = false;
    for entry in entries {
        let StoredLauncher { view, hidden } = entry;
        let launcher_id = view.launcher_id.clone();
        if let Some(&position) = index.get(&launcher_id) {
            changed = true;
            let existing = &mut result[position];
            merge_launcher(&mut existing.view, view);
            existing.hidden = existing.hidden || hidden;
            continue;
        }
        index.insert(launcher_id, result.len());
        result.push(StoredLauncher { view, hidden });
    }
    (result, changed)
}

/// 内置启动器列表：只保留系统自带能力（资源管理器/访达、终端），其余软件依赖系统扫描或手动添加。
///
/// 两项都可打开目录与任意文件；界面按平台显示名称，不落盘。
pub fn builtin_launchers() -> Vec<LauncherView> {
    vec![
        builtin(
            "explorer",
            explorer_display_name(),
            "explorer",
            true,
            vec!["*".to_string()],
        ),
        builtin("terminal", "终端", "terminal", true, vec!["*".to_string()]),
    ]
}

// 内置文件管理器显示名称：Windows 为资源管理器，macOS 为访达，其它平台为文件管理器。
fn explorer_display_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "资源管理器"
    }
    #[cfg(target_os = "macos")]
    {
        "访达"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "文件管理器"
    }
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
        sources: vec![LauncherSource::Builtin],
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
