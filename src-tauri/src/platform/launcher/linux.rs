//! Linux 启动器扫描：按 freedesktop XDG 规范读取桌面入口并启动。
//!
//! 应用目录取自 XDG Base Directory 规范（`$XDG_DATA_HOME` 与 `$XDG_DATA_DIRS`），
//! 同名桌面入口按 desktop file ID 去重并保留高优先级目录版本；图标查找见 `icons` 子模块。

use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::{LauncherKind, LauncherSource, LauncherView};

use super::ResolvedShortcut;
use super::desktop_entry_visible;
use super::infer_capabilities;
use super::normalize_target_key;
use super::parse_desktop_control;
use super::parse_desktop_entry;
use super::stable_hash;
use crate::platform::linux_xdg;

mod icons;

pub(super) use icons::extract_icons;

/// 扫描 XDG 应用目录下的 .desktop 桌面入口。
pub(super) fn scan_system() -> anyhow::Result<Vec<LauncherView>> {
    let dirs = application_dirs();
    let current_desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let path_env = std::env::var("PATH").unwrap_or_default();
    let mut seen_ids: BTreeSet<String> = BTreeSet::new();
    let mut launchers: Vec<LauncherView> = Vec::new();
    for dir in &dirs {
        collect_desktop_dir(
            dir,
            "",
            &current_desktop,
            &path_env,
            &mut seen_ids,
            &mut launchers,
        );
    }
    Ok(launchers)
}

// 递归扫描单个应用目录：桌面入口 ID 用相对路径（目录间隔替换成连字符）表示。
fn collect_desktop_dir(
    dir: &Path,
    relative: &str,
    current_desktop: &str,
    path_env: &str,
    seen_ids: &mut BTreeSet<String>,
    launchers: &mut Vec<LauncherView>,
) {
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
            // 符号链接目录跳过避免目录环；符号链接文件按普通桌面入口读取。
            match cogx_fs::metadata(&path) {
                Ok(metadata) if metadata.is_dir() => continue,
                Ok(_) => false,
                Err(_) => continue,
            }
        } else {
            file_type.is_dir()
        };
        let name = entry.file_name().to_string_lossy().to_string();
        if is_dir {
            let next_relative = if relative.is_empty() {
                name
            } else {
                format!("{relative}-{name}")
            };
            collect_desktop_dir(
                &path,
                &next_relative,
                current_desktop,
                path_env,
                seen_ids,
                launchers,
            );
            continue;
        }
        if !name.to_ascii_lowercase().ends_with(".desktop") {
            continue;
        }
        let desktop_id = if relative.is_empty() {
            name
        } else {
            format!("{relative}-{name}")
        };
        if !seen_ids.insert(desktop_id) {
            continue;
        }
        let Some(text) = super::read_text_optional(&path) else {
            continue;
        };
        let Some(entry) = parse_desktop_entry(&text) else {
            continue;
        };
        let control = parse_desktop_control(&text);
        if !desktop_entry_visible(&control, current_desktop) {
            continue;
        }
        if let Some(try_exec) = control.try_exec.as_deref()
            && !executable_in_path(try_exec, path_env)
        {
            continue;
        }
        let (open_directory, open_files) = infer_capabilities(&entry.name, &entry.exec);
        let key = format!("{}:{}", normalize_target_key(&entry.exec), entry.name);
        launchers.push(LauncherView {
            launcher_id: format!("scan.{}", stable_hash(&key)),
            name: entry.name,
            icon: entry.icon,
            target: entry.exec,
            args: entry.args,
            sources: vec![LauncherSource::Applications],
            kind: LauncherKind::Desktop,
            open_directory,
            open_files,
            publisher: None,
            version: None,
            install_dir: None,
        });
    }
}

// 按 XDG 规范组装应用入口目录：用户数据目录优先，其次是系统数据目录与 Flatpak 导出目录。
fn application_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(data_home) = linux_xdg::data_home() {
        push_unique_dir(&mut dirs, data_home.join("applications"));
        push_unique_dir(
            &mut dirs,
            data_home.join("flatpak/exports/share/applications"),
        );
    }
    for data_dir in linux_xdg::data_dirs() {
        push_unique_dir(&mut dirs, data_dir.join("applications"));
    }
    push_unique_dir(
        &mut dirs,
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    );
    dirs
}

// 路径去重追加：保持先前目录的优先级。
fn push_unique_dir(dirs: &mut Vec<PathBuf>, dir: PathBuf) {
    if !dirs.iter().any(|item| item == &dir) {
        dirs.push(dir);
    }
}

// 判断 TryExec 指定的程序是否可在 PATH 中找到（或本身就是可执行文件路径）。
fn executable_in_path(command: &str, path_env: &str) -> bool {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains('/') {
        return is_executable_file(Path::new(trimmed));
    }
    for dir in path_env.split(':') {
        if dir.is_empty() {
            continue;
        }
        if is_executable_file(&Path::new(dir).join(trimmed)) {
            return true;
        }
    }
    false
}

// 判断路径是否为带可执行权限的普通文件。
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match cogx_fs::metadata(path) {
        Ok(metadata) => metadata.is_file() && metadata.permissions().mode() & 0o111 != 0,
        Err(_) => false,
    }
}

// Linux 不支持 .lnk，手动解析时退回原路径。
pub(super) fn resolve_lnk(path: &Path) -> ResolvedShortcut {
    ResolvedShortcut {
        target: path.to_string_lossy().to_string(),
        args: String::new(),
        icon: None,
    }
}

/// 启动桌面入口或可执行文件。
pub(super) fn launch_target(
    target: &str,
    _kind: LauncherKind,
    template: &str,
    path: &Path,
) -> anyhow::Result<()> {
    let mut command = Command::new(target);
    command.args(super::build_launch_args(template, path));
    command
        .spawn()
        .map_err(|error| CogxError::internal(format!("failed to launch {target}: {error}")))?;
    Ok(())
}

/// UWP 应用仅在 Windows 上存在。
pub(super) fn launch_uwp(_app_id: &str) -> anyhow::Result<()> {
    Err(CogxError::new(
        ErrorCode::NotSupported,
        "UWP apps are only supported on Windows",
    )
    .into())
}

/// 直接启动可执行文件（不附带文件路径参数）。
pub(super) fn launch_plain(target: &str, _kind: LauncherKind) -> anyhow::Result<()> {
    Command::new(target)
        .spawn()
        .map_err(|error| CogxError::internal(format!("failed to launch {target}: {error}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::application_dirs;
    use super::executable_in_path;

    // 覆盖：TryExec 判断按 PATH 查找可执行文件，绝对路径只认可执行文件本身。
    #[test]
    fn checks_executable_in_path() -> anyhow::Result<()> {
        let root = std::env::temp_dir().join("cogx-linux-path-test");
        let _ = cogx_fs::remove_dir_all(&root);
        cogx_fs::create_dir_all(&root)?;
        let program = root.join("demo-app");
        cogx_fs::write(&program, b"#!/bin/sh\n")?;
        {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = cogx_fs::metadata(&program)?.permissions();
            permissions.set_mode(0o755);
            std::fs::set_permissions(&program, permissions)?;
        }
        let path_env = root.to_string_lossy().to_string();
        assert!(executable_in_path("demo-app", &path_env));
        assert!(!executable_in_path("missing-app", &path_env));
        assert!(executable_in_path(&program.to_string_lossy(), ""));
        let _ = cogx_fs::remove_dir_all(&root);
        Ok(())
    }

    // 覆盖：应用入口目录以用户数据目录开头且不含重复项。
    #[test]
    fn builds_application_dirs_without_duplicates() {
        let dirs = application_dirs();
        let mut seen: Vec<String> = Vec::new();
        for dir in &dirs {
            let text = dir.to_string_lossy().to_string();
            assert!(!seen.contains(&text));
            seen.push(text);
        }
    }
}
