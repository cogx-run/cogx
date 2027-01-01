//! Windows 卸载项与 Steam 路径：直接调用注册表 API 读取。

use std::path::Path;

use cogx_core::contract::LauncherKind;
use cogx_core::contract::LauncherSource;
use cogx_core::contract::LauncherView;
use windows::Win32::System::Registry::HKEY;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

use super::super::clean_icon;
use super::super::expand_env_vars;
use super::super::infer_capabilities;
use super::super::normalize_target_key;
use super::super::stable_hash;
use super::find_exe_in_dir;
use super::trim_optional;
use crate::platform::win_registry::RegKey;

/// 注册表卸载项字段：显示名、图标位置、安装目录、版本与发布者。
struct RegistryEntry {
    name: String,
    icon: String,
    install_dir: String,
    version: String,
    publisher: String,
}

/// 扫描三个注册表卸载项根键（64 位程序、32 位程序与当前用户）并转成启动器记录。
pub(super) fn scan_registry() -> Vec<LauncherView> {
    let mut entries: Vec<RegistryEntry> = Vec::new();
    collect_uninstall_entries(
        HKEY_LOCAL_MACHINE,
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        &mut entries,
    );
    collect_uninstall_entries(
        HKEY_LOCAL_MACHINE,
        "SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        &mut entries,
    );
    collect_uninstall_entries(
        HKEY_CURRENT_USER,
        "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall",
        &mut entries,
    );
    let mut launchers: Vec<LauncherView> = Vec::new();
    for entry in &entries {
        if let Some(view) = registry_launcher(entry) {
            launchers.push(view);
        }
    }
    launchers
}

/// 读取当前用户注册表中的 Steam 安装路径（HKCU\Software\Valve\Steam 的 SteamPath 值）。
pub(super) fn steam_path() -> String {
    let Some(key) = RegKey::open(HKEY_CURRENT_USER, "Software\\Valve\\Steam") else {
        return String::new();
    };
    key.string("SteamPath").unwrap_or_default()
}

// 遍历一个卸载项根键：只收录有显示名且有图标或安装目录的条目。
fn collect_uninstall_entries(root: HKEY, subkey: &str, output: &mut Vec<RegistryEntry>) {
    let Some(parent) = RegKey::open(root, subkey) else {
        return;
    };
    for name in parent.subkeys() {
        let Some(key) = RegKey::open(root, &format!("{subkey}\\{name}")) else {
            continue;
        };
        let display_name = key.string("DisplayName").unwrap_or_default();
        if display_name.trim().is_empty() {
            continue;
        }
        let icon = key.string("DisplayIcon").unwrap_or_default();
        let install_dir = key.string("InstallLocation").unwrap_or_default();
        if icon.trim().is_empty() && install_dir.trim().is_empty() {
            continue;
        }
        output.push(RegistryEntry {
            name: display_name,
            icon,
            install_dir,
            version: key.string("DisplayVersion").unwrap_or_default(),
            publisher: key.string("Publisher").unwrap_or_default(),
        });
    }
}

// 把注册表卸载项转成启动器记录；目标优先取 DisplayIcon 指向的 exe，否则扫描安装目录。
fn registry_launcher(entry: &RegistryEntry) -> Option<LauncherView> {
    let name = entry.name.trim();
    if name.is_empty() {
        return None;
    }
    let install_dir = expand_env_vars(&entry.install_dir);
    let target = registry_target(entry, &install_dir)?;
    let (open_directory, open_files) = infer_capabilities(name, &target);
    Some(LauncherView {
        launcher_id: format!("scan.{}", stable_hash(&normalize_target_key(&target))),
        name: name.to_string(),
        icon: clean_icon(&entry.icon),
        target,
        args: String::new(),
        sources: vec![LauncherSource::Registry],
        kind: LauncherKind::Exe,
        open_directory,
        open_files,
        publisher: trim_optional(&entry.publisher),
        version: trim_optional(&entry.version),
        install_dir: trim_optional(&install_dir),
    })
}

// 解析注册表项的启动目标：优先 DisplayIcon 的 exe，其次安装目录内匹配名称的 exe。
fn registry_target(entry: &RegistryEntry, install_dir: &str) -> Option<String> {
    if let Some(icon) = clean_icon(&entry.icon) {
        let expanded = expand_env_vars(&icon);
        let path = Path::new(&expanded);
        let is_exe = path
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);
        if is_exe && path.is_file() {
            return Some(expanded);
        }
    }
    if install_dir.is_empty() {
        return None;
    }
    find_exe_in_dir(Path::new(install_dir), &entry.name)
}
