//! Linux 启动器扫描：桌面入口（.desktop）目录。

use std::path::{Path, PathBuf};
use std::process::Command;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::{LauncherKind, LauncherSource, LauncherView};

use super::ResolvedShortcut;
use super::infer_capabilities;
use super::normalize_target_key;
use super::parse_desktop_entry;
use super::stable_hash;

/// 扫描系统与应用目录下的 .desktop 桌面入口。
pub(super) fn scan_system() -> Vec<LauncherView> {
    let mut dirs: Vec<PathBuf> = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(PathBuf::from(&home).join(".local/share/applications"));
        dirs.push(PathBuf::from(&home).join(".local/share/flatpak/exports/share/applications"));
    }
    let mut launchers: Vec<LauncherView> = Vec::new();
    for dir in dirs {
        let entries = match cogx_fs::read_dir(&dir) {
            Ok(value) => value,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let extension = path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            if !extension.eq_ignore_ascii_case("desktop") {
                continue;
            }
            let Some(text) = super::read_text_optional(&path) else {
                continue;
            };
            let Some(entry) = parse_desktop_entry(&text) else {
                continue;
            };
            let (open_directory, open_files) = infer_capabilities(&entry.name, &entry.exec);
            let key = format!("{}:{}", normalize_target_key(&entry.exec), entry.name);
            launchers.push(LauncherView {
                launcher_id: format!("scan.{}", stable_hash(&key)),
                name: entry.name,
                icon: entry.icon,
                target: entry.exec,
                args: entry.args,
                source: LauncherSource::Applications,
                kind: LauncherKind::Desktop,
                open_directory,
                open_files,
                publisher: None,
                version: None,
                install_dir: None,
            });
        }
    }
    launchers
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
