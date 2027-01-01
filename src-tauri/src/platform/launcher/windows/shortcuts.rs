//! Windows 开始菜单快捷方式：Known Folder 定位开始菜单，COM IShellLinkW 解析 .lnk。

use std::path::Path;
use std::path::PathBuf;

use cogx_core::contract::LauncherKind;
use cogx_core::contract::LauncherSource;
use cogx_core::contract::LauncherView;
use windows::Win32::System::Com::CLSCTX_INPROC_SERVER;
use windows::Win32::System::Com::CoCreateInstance;
use windows::Win32::System::Com::IPersistFile;
use windows::Win32::System::Com::STGM_READ;
use windows::Win32::UI::Shell::FOLDERID_CommonPrograms;
use windows::Win32::UI::Shell::FOLDERID_Programs;
use windows::Win32::UI::Shell::IShellLinkW;
use windows::Win32::UI::Shell::KF_FLAG_DEFAULT;
use windows::Win32::UI::Shell::SHGetKnownFolderPath;
use windows::Win32::UI::Shell::ShellLink;
use windows::core::Interface;
use windows::core::PCWSTR;

use super::super::ResolvedShortcut;
use super::super::clean_icon;
use super::super::expand_env_vars;
use super::super::infer_capabilities;
use super::super::normalize_target_key;
use super::super::stable_hash;
use crate::platform::win_com::ComGuard;
use crate::platform::win_com::take_pwstr;
use crate::platform::win_com::wide_buffer_to_string;
use crate::platform::win_com::wide_null_terminated;

/// 从 .lnk 解析出的快捷方式字段：显示名、目标路径、参数与图标位置。
struct ShortcutEntry {
    name: String,
    target: String,
    args: String,
    icon: Option<String>,
}

/// 扫描当前用户与所有用户的开始菜单 Programs 目录，解析全部 .lnk 快捷方式。
pub(super) fn scan_shortcuts() -> anyhow::Result<Vec<LauncherView>> {
    let _guard = ComGuard::new()?;
    let mut files: Vec<PathBuf> = Vec::new();
    // 微软文档：FOLDERID_Programs 与 FOLDERID_CommonPrograms 分别对应当前用户与所有用户的开始菜单 Programs 目录。
    for folder_id in [&FOLDERID_Programs, &FOLDERID_CommonPrograms] {
        let path = unsafe { SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, None) };
        let Ok(pointer) = path else {
            continue;
        };
        // SHGetKnownFolderPath 返回的内存由调用方用 CoTaskMemFree 释放。
        let root = take_pwstr(pointer);
        if root.is_empty() {
            continue;
        }
        collect_lnk_files(Path::new(&root), &mut files);
    }
    let mut launchers: Vec<LauncherView> = Vec::new();
    for file in files {
        let Some(entry) = read_shortcut(&file) else {
            continue;
        };
        if let Some(view) = shortcut_launcher(&entry) {
            launchers.push(view);
        }
    }
    Ok(launchers)
}

/// 解析 Windows .lnk 快捷方式的目标、参数与图标（手动添加启动器时使用）。
pub(crate) fn resolve_lnk(path: &Path) -> ResolvedShortcut {
    let empty = ResolvedShortcut {
        target: String::new(),
        args: String::new(),
        icon: None,
    };
    let Ok(_guard) = ComGuard::new() else {
        return empty;
    };
    let Some(entry) = read_shortcut(path) else {
        return empty;
    };
    ResolvedShortcut {
        target: entry.target,
        args: entry.args,
        icon: entry.icon,
    }
}

// 递归收集开始菜单目录下的 .lnk 文件；不跟随符号链接，避免目录环。
fn collect_lnk_files(dir: &Path, output: &mut Vec<PathBuf>) {
    let entries = match cogx_fs::read_dir(dir) {
        Ok(value) => value,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        let is_dir = if file_type.is_symlink() {
            // 符号链接目录跳过避免目录环；符号链接文件按普通快捷方式读取。
            match cogx_fs::metadata(&path) {
                Ok(metadata) if metadata.is_dir() => continue,
                Ok(_) => false,
                Err(_) => continue,
            }
        } else {
            file_type.is_dir()
        };
        if is_dir {
            collect_lnk_files(&path, output);
            continue;
        }
        let is_lnk = path
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.eq_ignore_ascii_case("lnk"))
            .unwrap_or(false);
        if is_lnk {
            output.push(path);
        }
    }
}

// 用 Shell Link COM 组件读取单个 .lnk；无目标路径或读取失败返回 None。
fn read_shortcut(path: &Path) -> Option<ShortcutEntry> {
    let link: IShellLinkW = unsafe {
        CoCreateInstance(
            &ShellLink,
            None::<&windows::core::IUnknown>,
            CLSCTX_INPROC_SERVER,
        )
    }
    .ok()?;
    let persist: IPersistFile = link.cast().ok()?;
    let wide_path = wide_null_terminated(&path.to_string_lossy());
    unsafe { persist.Load(PCWSTR(wide_path.as_ptr()), STGM_READ) }.ok()?;
    // 标志 0 表示按 Shell 规则解析目标并展开环境变量；pfd 允许为空指针。
    let mut target_buffer = vec![0u16; 1024];
    let target = match unsafe { link.GetPath(&mut target_buffer, std::ptr::null_mut(), 0) } {
        Ok(()) => wide_buffer_to_string(&target_buffer),
        Err(_) => String::new(),
    };
    if target.trim().is_empty() {
        return None;
    }
    let mut args_buffer = vec![0u16; 1024];
    let args = match unsafe { link.GetArguments(&mut args_buffer) } {
        Ok(()) => wide_buffer_to_string(&args_buffer),
        Err(_) => String::new(),
    };
    let name = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .trim()
        .to_string();
    Some(ShortcutEntry {
        name,
        target: target.trim().to_string(),
        args,
        icon: read_icon_location(&link),
    })
}

// 读取快捷方式图标位置并按 "path,index" 形式清理；无图标返回 None。
fn read_icon_location(link: &IShellLinkW) -> Option<String> {
    let mut icon_buffer = vec![0u16; 1024];
    let mut icon_index = 0i32;
    let result = unsafe { link.GetIconLocation(&mut icon_buffer, &mut icon_index) };
    if result.is_err() {
        return None;
    }
    let icon_path = wide_buffer_to_string(&icon_buffer);
    let trimmed = icon_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    clean_icon(&format!("{trimmed},{icon_index}"))
}

// 把快捷方式转成启动器记录；忽略卸载项与无效目标。
fn shortcut_launcher(entry: &ShortcutEntry) -> Option<LauncherView> {
    let target = expand_env_vars(&entry.target);
    if target.is_empty() {
        return None;
    }
    let lower = target.to_lowercase();
    if lower.ends_with(".url") || lower.contains("uninstall") {
        return None;
    }
    let name = if entry.name.trim().is_empty() {
        Path::new(&target).file_stem()?.to_str()?.to_string()
    } else {
        entry.name.trim().to_string()
    };
    let kind = if lower.ends_with(".exe") {
        LauncherKind::Exe
    } else if Path::new(&target).is_dir() {
        LauncherKind::Directory
    } else {
        LauncherKind::Exe
    };
    let (open_directory, open_files) = infer_capabilities(&name, &target);
    Some(LauncherView {
        launcher_id: format!("scan.{}", stable_hash(&normalize_target_key(&target))),
        name,
        icon: entry.icon.clone(),
        install_dir: Path::new(&target)
            .parent()
            .map(|parent| parent.to_string_lossy().to_string()),
        target,
        args: entry.args.trim().to_string(),
        sources: vec![LauncherSource::StartMenu],
        kind,
        open_directory,
        open_files,
        publisher: None,
        version: None,
    })
}
