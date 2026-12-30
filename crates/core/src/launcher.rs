//! 启动器规则与存储：内置启动器、能力推断、用户覆盖与 `launchers.json` 单写者；平台扫描与启动在 `src-tauri/src/platform/launcher`。
//!
//! 扫描结果缓存在全局缓存目录 `cache/launchers/`，供启动时直接复用与缓存管理清理。

use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::CogxError;
use crate::contract::LauncherCacheView;
use crate::contract::host_api::LauncherUpdateParams;
use crate::contract::{LauncherKind, LauncherSource, LauncherView};
use crate::file::{directory_stats, load_json_or_default, write_json_atomic};
use crate::time::now_unix_ms;

/// 程序启动器图标路由前缀：宿主域只读路由，指向缓存目录中的 PNG 图标。
pub const LAUNCHER_ICON_ROUTE_PREFIX: &str = "/__cogx_launcher_icon/";

/// 拼出程序启动器缓存图标的访问路径。
pub fn launcher_icon_route(launcher_id: &str) -> String {
    format!("{LAUNCHER_ICON_ROUTE_PREFIX}{launcher_id}.png")
}

/// 从请求路径解析启动器图标标识；非图标路由或非法标识返回 None。
pub fn parse_launcher_icon_path(path: &str) -> Option<String> {
    let rest = path.strip_prefix(LAUNCHER_ICON_ROUTE_PREFIX)?;
    let launcher_id = rest.strip_suffix(".png")?;
    if !is_valid_launcher_icon_id(launcher_id) {
        return None;
    }
    Some(launcher_id.to_string())
}

/// 启动器标识是否可作缓存图标文件名：只允许字母数字与 `.` `-` `_`。
pub fn is_valid_launcher_icon_id(value: &str) -> bool {
    if value.is_empty() || value.len() > 128 {
        return false;
    }
    value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
}

/// 扫描缓存落盘结构：扫描时间与扫描到的原始启动器列表。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LauncherScanCache {
    #[serde(default)]
    scanned_at: i64,
    #[serde(default)]
    items: Vec<LauncherView>,
}

/// 汇总程序启动器扫描缓存：目录占用、扫描应用数量与最近扫描时间。
pub fn launcher_cache_summary(cache_dir: &Path) -> LauncherCacheView {
    let mut size_bytes: u64 = 0;
    if let Ok(metadata) = cogx_fs::symlink_metadata(cache_dir)
        && metadata.is_dir()
        && let Ok((bytes, _)) = directory_stats(cache_dir)
    {
        size_bytes = bytes;
    }
    let cache = load_json_or_default::<LauncherScanCache>(
        &cache_dir.join("launchers.json"),
        "launcher cache",
    )
    .0;
    LauncherCacheView {
        count: cache.items.len() as u64,
        size_bytes,
        updated_at: cache.scanned_at,
    }
}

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

/// 启动器存储：只由 CoreRuntime 单线程写入；平台扫描结果缓存在内存并落盘到 `cache/launchers/launchers.json`。
pub struct LauncherStore {
    path: PathBuf,
    /// 扫描缓存目录：`cache/launchers`，图标在其下 `icons/`。
    cache_dir: PathBuf,
    data: LauncherStoreData,
    scanned: Option<Vec<LauncherView>>,
    /// 最近一次扫描时间（Unix 毫秒）；从未扫描为空。
    scanned_at: Option<i64>,
}

impl LauncherStore {
    /// 从磁盘加载启动器配置与扫描缓存；文件缺失按空配置处理，损坏时回退默认并返回警告。
    pub fn load(path: PathBuf, cache_dir: PathBuf) -> (Self, Option<String>) {
        let (data, warning) = load_json_or_default::<LauncherStoreData>(&path, "launcher store");
        let mut scanned: Option<Vec<LauncherView>> = None;
        let mut scanned_at: Option<i64> = None;
        let mut cache_warning: Option<String> = None;
        let cache_path = cache_dir.join("launchers.json");
        if cogx_fs::metadata(&cache_path).is_ok() {
            let (cache, parsed_warning) =
                load_json_or_default::<LauncherScanCache>(&cache_path, "launcher cache");
            if let Some(text) = parsed_warning {
                cache_warning = Some(text);
            } else {
                scanned = Some(cache.items);
                scanned_at = Some(cache.scanned_at);
            }
        }
        (
            Self {
                path,
                cache_dir,
                data,
                scanned,
                scanned_at,
            },
            warning.or(cache_warning),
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
    ///
    /// 扫描结果同步落盘到 `cache/launchers/launchers.json`，写缓存失败不影响本次返回。
    pub fn sync_scanned(&mut self, scanned: Vec<LauncherView>) -> Vec<LauncherView> {
        let scanned_at = now_unix_ms();
        self.scanned = Some(scanned);
        self.scanned_at = Some(scanned_at);
        let _ = self.persist_scan_cache();
        self.list()
    }

    /// 列出被用户隐藏的启动器：只包含仍存在于内置、扫描或手动记录中的条目，并叠加覆盖配置。
    pub fn hidden_list(&self) -> Vec<LauncherView> {
        let scanned = self.scanned.as_deref().unwrap_or(&[]);
        let bases = builtin_launchers()
            .into_iter()
            .chain(scanned.iter().cloned())
            .chain(self.data.custom.iter().cloned());
        let mut result: Vec<LauncherView> = Vec::new();
        for base in bases {
            if !self.data.hidden.contains(&base.launcher_id) {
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

    /// 取消隐藏启动器：从隐藏列表移除并落盘；原本不在隐藏列表时返回 false。
    pub fn unhide(&mut self, launcher_id: &str) -> anyhow::Result<bool> {
        if !self.data.hidden.iter().any(|item| item == launcher_id) {
            return Ok(false);
        }
        let mut next = self.data.clone();
        next.hidden.retain(|item| item != launcher_id);
        self.persist(&next)?;
        self.data = next;
        Ok(true)
    }

    /// 最近一次系统扫描时间（Unix 毫秒）；从未扫描返回 None。
    pub fn scanned_at(&self) -> Option<i64> {
        self.scanned_at
    }

    /// 是否已经完成过至少一次系统扫描；供前端首次进入页面时决定是否自动扫描。
    pub fn has_scanned(&self) -> bool {
        self.scanned.is_some()
    }

    /// 清理扫描缓存目录与内存扫描结果，返回释放的字节数；无缓存返回 0。
    pub fn clear_scanned_cache(&mut self) -> u64 {
        let freed = match cogx_fs::symlink_metadata(&self.cache_dir) {
            Ok(metadata) if metadata.is_dir() => {
                let bytes = directory_stats(&self.cache_dir)
                    .map(|(bytes, _)| bytes)
                    .unwrap_or(0);
                let _ = cogx_fs::remove_dir_all(&self.cache_dir);
                bytes
            }
            _ => 0,
        };
        self.reset_scanned();
        freed
    }

    /// 仅清空内存中的扫描结果（缓存目录已被整体清空时使用）。
    pub fn reset_scanned(&mut self) {
        self.scanned = None;
        self.scanned_at = None;
    }

    // 把当前扫描结果写入缓存文件；目录不存在时先创建。
    fn persist_scan_cache(&self) -> anyhow::Result<()> {
        let Some(scanned) = &self.scanned else {
            return Ok(());
        };
        cogx_fs::create_dir_all(&self.cache_dir)?;
        let cache = LauncherScanCache {
            scanned_at: self.scanned_at.unwrap_or_default(),
            items: scanned.clone(),
        };
        write_json_atomic(&self.cache_dir.join("launchers.json"), &cache)?;
        Ok(())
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
            next.overrides.remove(launcher_id);
        } else if !next.hidden.iter().any(|item| item == launcher_id) {
            // 扫描项只是隐藏，保留用户编辑过的名称、参数与能力覆盖。
            next.hidden.push(launcher_id.to_string());
        }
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
