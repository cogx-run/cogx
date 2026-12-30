//! 程序启动器规则与存储：内置启动器、能力推断与 `launchers.json` 单写者；平台扫描与启动在 `src-tauri/src/platform/launcher`。
//!
//! `~/.cogx_global/launchers.json` 保存完整程序列表（扫描程序副本与手动添加项，含名称、图标、参数、能力与隐藏状态），
//! 修改与隐藏都直接写这份文件；`cache/launchers/` 只保存系统扫描快照与图标缓存。

use std::collections::BTreeMap;
use std::collections::BTreeSet;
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

/// 扫描缓存落盘结构：扫描时间与扫描到的原始启动器列表（只作副本，不承载用户修改）。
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

/// 落盘的扫描程序记录：完整保存用户可编辑字段与隐藏状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredLauncher {
    #[serde(flatten)]
    view: LauncherView,
    #[serde(default)]
    hidden: bool,
}

/// 启动器落盘数据：扫描程序副本与手动添加项。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LauncherStoreData {
    #[serde(default)]
    scanned: Vec<StoredLauncher>,
    #[serde(default)]
    custom: Vec<LauncherView>,
}

/// 启动器存储：只由 CoreRuntime 单线程写入；程序列表以 `launchers.json` 为准，缓存目录只存扫描快照与图标。
pub struct LauncherStore {
    path: PathBuf,
    /// 扫描缓存目录：`cache/launchers`，图标在其下 `icons/`。
    cache_dir: PathBuf,
    data: LauncherStoreData,
    /// 扫描快照时间（Unix 毫秒）；缓存被清理后为空。
    cache_scanned_at: Option<i64>,
}

impl LauncherStore {
    /// 从磁盘加载程序列表与扫描缓存；旧数据中的重复扫描记录会合并为一条并追加来源。
    pub fn load(path: PathBuf, cache_dir: PathBuf) -> (Self, Option<String>) {
        let (mut data, warning) =
            load_json_or_default::<LauncherStoreData>(&path, "launcher store");
        let cache_path = cache_dir.join("launchers.json");
        let mut cache: Option<LauncherScanCache> = None;
        let mut cache_warning: Option<String> = None;
        if cogx_fs::metadata(&cache_path).is_ok() {
            let (parsed, parsed_warning) =
                load_json_or_default::<LauncherScanCache>(&cache_path, "launcher cache");
            if let Some(text) = parsed_warning {
                cache_warning = Some(text);
            } else {
                cache = Some(parsed);
            }
        }
        let (healed, changed) = heal_scanned(data.scanned);
        data.scanned = healed;
        let store = Self {
            path,
            cache_dir,
            data,
            cache_scanned_at: cache.map(|item| item.scanned_at),
        };
        if changed {
            let _ = store.persist(&store.data);
        }
        (store, warning.or(cache_warning))
    }

    /// 列出全部可用启动器：内置项、未隐藏的扫描项与手动添加项。
    pub fn list(&self) -> Vec<LauncherView> {
        let mut result = builtin_launchers();
        for entry in &self.data.scanned {
            if !entry.hidden {
                result.push(entry.view.clone());
            }
        }
        result.extend(self.data.custom.iter().cloned());
        result
    }

    /// 列出被隐藏的扫描程序。
    pub fn hidden_list(&self) -> Vec<LauncherView> {
        let mut result: Vec<LauncherView> = Vec::new();
        for entry in &self.data.scanned {
            if entry.hidden {
                result.push(entry.view.clone());
            }
        }
        result
    }

    /// 写入一次系统扫描结果：同目标程序先合并来源，再与落盘扫描记录对比——
    /// 新增的加入、消失的移除、已有保留用户编辑与隐藏状态；手动添加项不参与对比。
    pub fn sync_scanned(&mut self, fresh: Vec<LauncherView>) -> Vec<LauncherView> {
        let scanned_at = now_unix_ms();
        let fresh = merge_scanned(fresh);
        let existing: BTreeMap<String, StoredLauncher> = self
            .data
            .scanned
            .iter()
            .cloned()
            .map(|entry| (entry.view.launcher_id.clone(), entry))
            .collect();
        // 手动添加项优先，扫描结果里同目标的程序不再重复出现。
        let manual_keys: BTreeSet<String> = self
            .data
            .custom
            .iter()
            .map(|item| normalize_target_key(&item.target))
            .collect();
        let mut next_scanned: Vec<StoredLauncher> = Vec::new();
        for item in &fresh {
            if manual_keys.contains(&normalize_target_key(&item.target)) {
                continue;
            }
            if let Some(old) = existing.get(&item.launcher_id) {
                let mut kept = old.clone();
                // 旧记录缺少图标时用本次扫描提取到的图标补上。
                if kept.view.icon.is_none() {
                    kept.view.icon = item.icon.clone();
                }
                next_scanned.push(kept);
            } else {
                next_scanned.push(StoredLauncher {
                    view: item.clone(),
                    hidden: false,
                });
            }
        }
        let mut next = self.data.clone();
        next.scanned = next_scanned;
        let _ = self.persist(&next);
        self.data = next;
        self.cache_scanned_at = Some(scanned_at);
        let _ = self.persist_scan_cache(scanned_at, &fresh);
        self.list()
    }

    /// 取消隐藏扫描程序：把落盘记录的隐藏标记改回未隐藏；原本未隐藏返回 false。
    pub fn unhide(&mut self, launcher_id: &str) -> anyhow::Result<bool> {
        let index = self
            .data
            .scanned
            .iter()
            .position(|entry| entry.view.launcher_id == launcher_id);
        let Some(index) = index else {
            return Ok(false);
        };
        if !self.data.scanned[index].hidden {
            return Ok(false);
        }
        let mut next = self.data.clone();
        next.scanned[index].hidden = false;
        self.persist(&next)?;
        self.data = next;
        Ok(true)
    }

    /// 最近一次系统扫描时间（Unix 毫秒）；缓存被清理后返回 None。
    pub fn scanned_at(&self) -> Option<i64> {
        self.cache_scanned_at
    }

    /// 是否已有可用的扫描快照；缓存被清理后返回 false，前端会重新触发扫描。
    pub fn has_scanned(&self) -> bool {
        self.cache_scanned_at.is_some()
    }

    /// 清理扫描缓存目录（快照与图标），返回释放字节数；`launchers.json` 中的程序列表保持不变。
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

    /// 仅清空内存中的扫描快照时间（缓存目录已被整体清空时使用）。
    pub fn reset_scanned(&mut self) {
        self.cache_scanned_at = None;
    }

    // 把原始扫描结果写入缓存快照；目录不存在时先创建。
    fn persist_scan_cache(&self, scanned_at: i64, items: &[LauncherView]) -> anyhow::Result<()> {
        cogx_fs::create_dir_all(&self.cache_dir)?;
        let cache = LauncherScanCache {
            scanned_at,
            items: items.to_vec(),
        };
        write_json_atomic(&self.cache_dir.join("launchers.json"), &cache)?;
        Ok(())
    }

    /// 按标识查找单个可见启动器（内置、未隐藏扫描项或手动项）。
    pub fn find(&self, launcher_id: &str) -> Option<LauncherView> {
        for base in builtin_launchers() {
            if base.launcher_id == launcher_id {
                return Some(base);
            }
        }
        for entry in &self.data.scanned {
            if !entry.hidden && entry.view.launcher_id == launcher_id {
                return Some(entry.view.clone());
            }
        }
        for item in &self.data.custom {
            if item.launcher_id == launcher_id {
                return Some(item.clone());
            }
        }
        None
    }

    /// 手动添加启动器记录：同目标已存在时拒绝；先写盘再更新内存。
    pub fn add(&mut self, record: LauncherView) -> anyhow::Result<LauncherView> {
        let key = normalize_target_key(&record.target);
        let mut known: Vec<LauncherView> = builtin_launchers();
        known.extend(self.data.scanned.iter().map(|entry| entry.view.clone()));
        known.extend(self.data.custom.iter().cloned());
        for existing in known {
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

    /// 更新启动器名称、图标、参数与能力：直接修改落盘记录并保存。
    pub fn update(&mut self, params: &LauncherUpdateParams) -> anyhow::Result<LauncherView> {
        let has_field = params.name.is_some()
            || params.icon.is_some()
            || params.args.is_some()
            || params.open_directory.is_some()
            || params.open_files.is_some();
        if !has_field {
            return Err(CogxError::invalid_argument(
                "launcher.update requires at least one field to update",
            )
            .into());
        }
        let mut next = self.data.clone();
        let target: &mut LauncherView = if let Some(item) = next
            .custom
            .iter_mut()
            .find(|item| item.launcher_id == params.launcher_id)
        {
            item
        } else if let Some(entry) = next
            .scanned
            .iter_mut()
            .find(|entry| entry.view.launcher_id == params.launcher_id)
        {
            &mut entry.view
        } else {
            if builtin_launchers()
                .iter()
                .any(|item| item.launcher_id == params.launcher_id)
            {
                return Err(
                    CogxError::invalid_argument("builtin launcher cannot be modified").into(),
                );
            }
            return Err(CogxError::not_found(format!(
                "launcher not found: {}",
                params.launcher_id
            ))
            .into());
        };
        if let Some(name) = &params.name {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Err(CogxError::invalid_argument("launcher name must not be empty").into());
            }
            target.name = trimmed.to_string();
        }
        if let Some(icon) = &params.icon {
            let trimmed = icon.trim();
            target.icon = if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_string())
            };
        }
        if let Some(args) = &params.args {
            target.args = args.trim().to_string();
        }
        if let Some(value) = params.open_directory {
            target.open_directory = value;
        }
        if let Some(values) = &params.open_files {
            target.open_files = normalize_extensions(values);
        }
        let updated = target.clone();
        self.persist(&next)?;
        self.data = next;
        Ok(updated)
    }

    /// 隐藏或删除启动器：扫描项把隐藏标记置为 true，手动项从落盘记录移除，内置项拒绝。
    pub fn delete(&mut self, launcher_id: &str) -> anyhow::Result<bool> {
        if builtin_launchers()
            .iter()
            .any(|item| item.launcher_id == launcher_id)
        {
            return Err(CogxError::invalid_argument("builtin launcher cannot be deleted").into());
        }
        let mut next = self.data.clone();
        if let Some(index) = next
            .custom
            .iter()
            .position(|item| item.launcher_id == launcher_id)
        {
            next.custom.remove(index);
            self.persist(&next)?;
            self.data = next;
            return Ok(true);
        }
        let Some(index) = next
            .scanned
            .iter()
            .position(|entry| entry.view.launcher_id == launcher_id)
        else {
            return Ok(false);
        };
        if next.scanned[index].hidden {
            return Ok(false);
        }
        next.scanned[index].hidden = true;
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

/// 合并同一次扫描里的重复程序：按目标路径归一化键合并为一条，来源追加去重，后续条目补齐缺失的元信息与能力。
pub fn merge_scanned(launchers: Vec<LauncherView>) -> Vec<LauncherView> {
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    let mut result: Vec<LauncherView> = Vec::with_capacity(launchers.len());
    for item in launchers {
        let key = normalize_target_key(&item.target);
        if let Some(&position) = index.get(&key) {
            let existing = &mut result[position];
            append_sources(existing, &item.sources);
            if existing.publisher.is_none() {
                existing.publisher = item.publisher;
            }
            if existing.version.is_none() {
                existing.version = item.version;
            }
            if existing.install_dir.is_none() {
                existing.install_dir = item.install_dir;
            }
            if existing.icon.is_none() {
                existing.icon = item.icon;
            }
            existing.open_directory = existing.open_directory || item.open_directory;
            merge_open_files(existing, &item.open_files);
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
fn heal_scanned(entries: Vec<StoredLauncher>) -> (Vec<StoredLauncher>, bool) {
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    let mut result: Vec<StoredLauncher> = Vec::with_capacity(entries.len());
    let mut changed = false;
    for entry in entries {
        let launcher_id = entry.view.launcher_id.clone();
        if let Some(&position) = index.get(&launcher_id) {
            changed = true;
            let existing = &mut result[position];
            append_sources(&mut existing.view, &entry.view.sources);
            if existing.view.publisher.is_none() {
                existing.view.publisher = entry.view.publisher;
            }
            if existing.view.version.is_none() {
                existing.view.version = entry.view.version;
            }
            if existing.view.install_dir.is_none() {
                existing.view.install_dir = entry.view.install_dir;
            }
            if existing.view.icon.is_none() {
                existing.view.icon = entry.view.icon;
            }
            existing.view.open_directory =
                existing.view.open_directory || entry.view.open_directory;
            merge_open_files(&mut existing.view, &entry.view.open_files);
            existing.hidden = existing.hidden || entry.hidden;
            continue;
        }
        index.insert(launcher_id, result.len());
        result.push(entry);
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

#[cfg(test)]
mod tests;
