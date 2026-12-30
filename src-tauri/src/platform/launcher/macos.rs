//! macOS 启动器扫描：`/Applications`、`~/Applications` 与 Steam 库。

use std::path::{Path, PathBuf};
use std::process::Command;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::{LauncherKind, LauncherSource, LauncherView};

use super::ResolvedShortcut;
use super::infer_capabilities;
use super::normalize_target_key;
use super::parse_acf_value;
use super::parse_vdf_paths;
use super::stable_hash;

/// 扫描应用程序目录与 Steam 游戏库。
pub(super) fn scan_system() -> Vec<LauncherView> {
    let mut launchers: Vec<LauncherView> = Vec::new();
    scan_apps_dir(
        Path::new("/Applications"),
        2,
        LauncherSource::Applications,
        &mut launchers,
    );
    if let Ok(home) = std::env::var("HOME") {
        let home_dir = PathBuf::from(home);
        scan_apps_dir(
            &home_dir.join("Applications"),
            2,
            LauncherSource::Applications,
            &mut launchers,
        );
        let steam_root = home_dir
            .join("Library")
            .join("Application Support")
            .join("Steam");
        scan_steam(&steam_root, &mut launchers);
    }
    launchers
}

// 递归扫描目录下的 .app 应用包，深度由 depth 限制。
fn scan_apps_dir(dir: &Path, depth: usize, source: LauncherSource, output: &mut Vec<LauncherView>) {
    let entries = match cogx_fs::read_dir(dir) {
        Ok(value) => value,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        if file_name.starts_with('.') {
            continue;
        }
        if file_name.to_lowercase().ends_with(".app") {
            if let Some(view) = app_launcher(&path, &file_name, source) {
                output.push(view);
            }
            continue;
        }
        if depth > 0 {
            scan_apps_dir(&path, depth - 1, source, output);
        }
    }
}

// 把单个 .app 应用包转成启动器记录。
fn app_launcher(path: &Path, file_name: &str, source: LauncherSource) -> Option<LauncherView> {
    let target = path.to_string_lossy().to_string();
    let name = file_name.trim_end_matches(".app").trim().to_string();
    if name.is_empty() {
        return None;
    }
    let (open_directory, open_files) = infer_capabilities(&name, &target);
    Some(LauncherView {
        launcher_id: format!("scan.{}", stable_hash(&normalize_target_key(&target))),
        name,
        icon: None,
        target,
        args: String::new(),
        source,
        kind: LauncherKind::App,
        open_directory,
        open_files,
        publisher: None,
        version: None,
        install_dir: None,
    })
}

// 扫描 Steam 游戏库：解析 libraryfolders.vdf 与 appmanifest 中的 .app 应用包。
fn scan_steam(root: &Path, output: &mut Vec<LauncherView>) {
    let mut libraries: Vec<PathBuf> = Vec::new();
    if root.is_dir() {
        libraries.push(root.to_path_buf());
    }
    let vdf = root.join("steamapps").join("libraryfolders.vdf");
    if let Some(text) = super::read_text_optional(&vdf) {
        for path in parse_vdf_paths(&text) {
            libraries.push(PathBuf::from(path));
        }
    }
    for library in libraries {
        let steamapps = library.join("steamapps");
        let entries = match cogx_fs::read_dir(&steamapps) {
            Ok(value) => value,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let file_name = entry.file_name().to_string_lossy().to_lowercase();
            if !file_name.starts_with("appmanifest_") || !file_name.ends_with(".acf") {
                continue;
            }
            let Some(text) = super::read_text_optional(&entry.path()) else {
                continue;
            };
            let Some(name) = parse_acf_value(&text, "name") else {
                continue;
            };
            let Some(install_name) = parse_acf_value(&text, "installdir") else {
                continue;
            };
            let app_dir = steamapps.join("common").join(&install_name);
            let Some(app_path) = find_app_bundle(&app_dir) else {
                continue;
            };
            let target = app_path.to_string_lossy().to_string();
            let (open_directory, open_files) = infer_capabilities(&name, &target);
            output.push(LauncherView {
                launcher_id: format!("scan.{}", stable_hash(&normalize_target_key(&target))),
                name,
                icon: None,
                target,
                args: String::new(),
                source: LauncherSource::Steam,
                kind: LauncherKind::App,
                open_directory,
                open_files,
                publisher: None,
                version: None,
                install_dir: Some(app_dir.to_string_lossy().to_string()),
            });
        }
    }
}

// 在游戏目录及其一级子目录内查找 .app 应用包。
fn find_app_bundle(dir: &Path) -> Option<PathBuf> {
    let entries = cogx_fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(".app") {
            return Some(path);
        }
    }
    let entries = cogx_fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let nested = match cogx_fs::read_dir(&path) {
            Ok(value) => value,
            Err(_) => continue,
        };
        for item in nested.flatten() {
            let candidate = item.path();
            if !candidate.is_dir() {
                continue;
            }
            let name = item.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".app") {
                return Some(candidate);
            }
        }
    }
    None
}

// macOS 不支持 .lnk，手动解析时退回原路径。
pub(super) fn resolve_lnk(path: &Path) -> ResolvedShortcut {
    ResolvedShortcut {
        target: path.to_string_lossy().to_string(),
        args: String::new(),
        icon: None,
    }
}

/// 启动 .app 应用包或普通可执行文件。
pub(super) fn launch_target(
    target: &str,
    kind: LauncherKind,
    template: &str,
    path: &Path,
) -> anyhow::Result<()> {
    if kind == LauncherKind::App {
        let mut command = Command::new("open");
        command.args(["-a", target]).arg(path);
        if !template.trim().is_empty() {
            command
                .arg("--args")
                .args(super::build_launch_args(template, path));
        }
        let status = command
            .status()
            .map_err(|error| CogxError::internal(format!("failed to launch {target}: {error}")))?;
        if !status.success() {
            return Err(CogxError::not_found(format!("{target} is not available")).into());
        }
        return Ok(());
    }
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
