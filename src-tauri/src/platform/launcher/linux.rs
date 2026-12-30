//! Linux 启动器扫描：桌面入口（.desktop）目录。

use std::path::{Path, PathBuf};
use std::process::Command;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::{LauncherKind, LauncherSource, LauncherView};

use super::ResolvedShortcut;
use super::infer_capabilities;
use super::launcher_icon_route;
use super::normalize_target_key;
use super::parse_desktop_entry;
use super::stable_hash;

/// 扫描系统与应用目录下的 .desktop 桌面入口。
pub(super) fn scan_system() -> anyhow::Result<Vec<LauncherView>> {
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
    Ok(launchers)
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

/// 按桌面入口的图标名在常见图标目录查找 PNG 并缓存，成功时写入宿主图标路由。
pub(super) fn extract_icons(launchers: &mut [LauncherView], icons_dir: &Path) {
    if cogx_fs::create_dir_all(icons_dir).is_err() {
        return;
    }
    for launcher in launchers.iter_mut() {
        let Some(icon) = launcher.icon.clone() else {
            continue;
        };
        let Some(source) = resolve_icon_png(&icon) else {
            continue;
        };
        let out = icons_dir.join(format!("{}.png", launcher.launcher_id));
        if cogx_fs::copy(&source, &out).is_ok()
            && cogx_fs::metadata(&out)
                .map(|meta| meta.len() > 0)
                .unwrap_or(false)
        {
            launcher.icon = Some(launcher_icon_route(&launcher.launcher_id));
        }
    }
}

// 定位图标名对应的 PNG 文件：绝对路径直接判断，图标名在主题目录与 pixmaps 中查找。
fn resolve_icon_png(icon: &str) -> Option<PathBuf> {
    let trimmed = icon.trim();
    if trimmed.is_empty() {
        return None;
    }
    let direct = Path::new(trimmed);
    if direct.is_file() {
        return (direct.extension().and_then(|value| value.to_str()) == Some("png"))
            .then(|| direct.to_path_buf());
    }
    let name = trimmed.strip_suffix(".png").unwrap_or(trimmed);
    let mut dirs: Vec<PathBuf> = vec![
        PathBuf::from("/usr/share/icons/hicolor/48x48/apps"),
        PathBuf::from("/usr/share/icons/hicolor/64x64/apps"),
        PathBuf::from("/usr/share/icons/hicolor/256x256/apps"),
        PathBuf::from("/usr/share/pixmaps"),
        PathBuf::from("/usr/share/icons"),
    ];
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/icons/hicolor/48x48/apps"));
    }
    for dir in dirs {
        let candidate = dir.join(format!("{name}.png"));
        if candidate.is_file() {
            return Some(candidate);
        }
        let direct_name = dir.join(trimmed);
        if direct_name.is_file()
            && direct_name.extension().and_then(|value| value.to_str()) == Some("png")
        {
            return Some(direct_name);
        }
    }
    None
}
