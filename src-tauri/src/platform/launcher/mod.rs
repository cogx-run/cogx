//! 平台能力：启动器扫描、内置启动器、手动解析与外部启动。
//!
//! 系统差异（Windows 开始菜单/注册表/Steam、macOS 应用目录/Steam、Linux XDG 桌面入口与图标主题）收在子模块，
//! 业务层只使用统一的 `LauncherView` 与 `launch` 入口；扫描与手动添加会把应用图标缓存到 `cache/launchers/icons`。

use std::path::Path;
use std::path::PathBuf;

use cogx_core::CogxError;
use cogx_core::contract::{LauncherKind, LauncherSource, LauncherView};
pub(super) use cogx_core::launcher::infer_capabilities;
pub(super) use cogx_core::launcher::launcher_icon_route;
pub(super) use cogx_core::launcher::normalize_target_key;
use tauri::AppHandle;

mod desktop;
mod parse;

#[cfg(test)]
mod tests;

#[cfg(all(unix, not(target_os = "macos")))]
use desktop::desktop_entry_visible;
#[cfg(all(unix, not(target_os = "macos")))]
use desktop::parse_desktop_control;
use desktop::parse_desktop_entry;
use parse::build_launch_args;
#[cfg(target_os = "macos")]
use parse::build_template_args;
use parse::clean_icon;
#[cfg(target_os = "windows")]
use parse::expand_env_vars;
#[cfg(any(target_os = "windows", target_os = "macos", test))]
use parse::parse_acf_value;
#[cfg(any(target_os = "windows", target_os = "macos", test))]
use parse::parse_vdf_paths;
use parse::read_text_optional;
use parse::stable_hash;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as imp;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as imp;

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod linux;
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
use linux as imp;

/// 快捷方式解析结果：目标路径、附加参数与图标位置。
pub(super) struct ResolvedShortcut {
    /// 解析出的目标路径；解析失败时为空。
    pub target: String,
    /// 快捷方式自带的参数。
    pub args: String,
    /// 图标位置文本。
    pub icon: Option<String>,
}

/// 扫描缓存下的图标目录：`cache/launchers/icons`。
pub(super) fn icons_dir(cache_dir: &Path) -> PathBuf {
    cache_dir.join("icons")
}

/// 扫描当前系统可用的外部应用：先清掉旧缓存快照与图标，再重新扫描、合并同程序来源并提取图标。
pub fn scan_system(cache_dir: &Path) -> anyhow::Result<Vec<LauncherView>> {
    let _ = cogx_fs::remove_dir_all(cache_dir);
    let launchers = imp::scan_system()?;
    // 不同来源命中同一个程序（如 Steam 库与注册表）时合并为一条并追加来源。
    let mut launchers = cogx_core::launcher::merge_scanned(launchers);
    imp::extract_icons(&mut launchers, &icons_dir(cache_dir));
    Ok(launchers)
}

/// 解析手动添加的启动器路径：`.lnk`、`.exe`、`.app`、`.desktop` 或目录，并尝试缓存图标。
pub fn resolve_manual(
    path: &str,
    name: Option<&str>,
    cache_dir: &Path,
) -> anyhow::Result<LauncherView> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err(CogxError::invalid_argument("launcher path must not be empty").into());
    }
    let path_ref = Path::new(trimmed);
    let metadata = cogx_fs::metadata(path_ref).map_err(|error| {
        CogxError::not_found(format!("launcher path is unavailable: {trimmed}: {error}"))
    })?;
    let extension = path_ref
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_lowercase();
    let kind: LauncherKind;
    let mut target = trimmed.to_string();
    let mut args = String::new();
    let mut icon: Option<String> = None;
    let mut default_name = file_stem_text(path_ref, trimmed);
    let mut install_dir: Option<String> = None;
    if metadata.is_dir() {
        if extension == "app" {
            kind = LauncherKind::App;
        } else {
            kind = LauncherKind::Directory;
            install_dir = Some(trimmed.to_string());
        }
    } else if extension == "lnk" {
        kind = LauncherKind::Lnk;
        let resolved = imp::resolve_lnk(path_ref);
        let resolved_target = resolved.target.trim().trim_matches('"').to_string();
        if resolved_target.is_empty() {
            return Err(CogxError::invalid_argument("shortcut target is empty").into());
        }
        target = resolved_target;
        args = resolved.args;
        icon = clean_icon(&resolved.icon.unwrap_or_default());
        let parent = Path::new(&target).parent();
        if let Some(parent) = parent {
            install_dir = Some(parent.to_string_lossy().to_string());
        }
    } else if extension == "desktop" {
        let text = cogx_fs::read_to_string(path_ref)?;
        let Some(entry) = parse_desktop_entry(&text) else {
            return Err(CogxError::invalid_argument("desktop entry is invalid").into());
        };
        kind = LauncherKind::Desktop;
        target = entry.exec;
        args = entry.args;
        icon = entry.icon;
        if !entry.name.is_empty() {
            default_name = entry.name;
        }
    } else if extension == "exe" || is_executable_file(path_ref) {
        kind = LauncherKind::Exe;
        let parent = path_ref.parent();
        if let Some(parent) = parent {
            install_dir = Some(parent.to_string_lossy().to_string());
        }
    } else {
        return Err(
            CogxError::invalid_argument(format!("unsupported launcher path: {trimmed}")).into(),
        );
    }
    let display_name = match name.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => value.to_string(),
        None => default_name,
    };
    let (open_directory, open_files) = infer_capabilities(&display_name, &target);
    let launcher_id = format!("manual.{}", stable_hash(&normalize_target_key(&target)));
    let mut list = vec![LauncherView {
        launcher_id,
        name: display_name,
        icon,
        target,
        args,
        sources: vec![LauncherSource::Manual],
        kind,
        open_directory,
        open_files,
        publisher: None,
        version: None,
        install_dir,
    }];
    imp::extract_icons(&mut list, &icons_dir(cache_dir));
    let view = list.remove(0);
    Ok(view)
}

// 判断 Unix 文件是否带可执行位；非 Unix 平台只看扩展名。
#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    match cogx_fs::metadata(path) {
        Ok(metadata) => metadata.is_file() && metadata.permissions().mode() & 0o111 != 0,
        Err(_) => false,
    }
}

#[cfg(not(unix))]
fn is_executable_file(_path: &Path) -> bool {
    false
}

/// 用指定启动器打开目录或文件；内置项走原有系统应用入口，其余按目标类型启动。
pub fn launch(launcher: &LauncherView, path: &Path, app: Option<&AppHandle>) -> anyhow::Result<()> {
    let cleaned = crate::platform::paths::strip_verbatim(path);
    let path = cleaned.as_path();
    if !path.exists() {
        return Err(
            CogxError::not_found(format!("path is unavailable: {}", path.display())).into(),
        );
    }
    if launcher.kind == LauncherKind::Builtin {
        return crate::platform::editor::launch_workspace_app(app, &launcher.launcher_id, path);
    }
    if launcher.kind == LauncherKind::Directory {
        return crate::platform::opener::open_directory(app, Path::new(&launcher.target));
    }
    if launcher.kind == LauncherKind::Uwp {
        return imp::launch_uwp(&launcher.target);
    }
    imp::launch_target(&launcher.target, launcher.kind, &launcher.args, path)
}

/// 直接启动程序启动器（不附带文件或目录路径），供插件坞程序启动器入口使用。
pub fn launch_plain(launcher: &LauncherView, app: Option<&AppHandle>) -> anyhow::Result<()> {
    if launcher.kind == LauncherKind::Builtin {
        return Err(CogxError::invalid_argument("builtin launcher requires a target path").into());
    }
    if launcher.kind == LauncherKind::Directory {
        return crate::platform::opener::open_directory(app, Path::new(&launcher.target));
    }
    if launcher.kind == LauncherKind::Uwp {
        return imp::launch_uwp(&launcher.target);
    }
    imp::launch_plain(&launcher.target, launcher.kind)
}

// 取路径的文件名或末级目录名，作为缺省显示名称。
fn file_stem_text(path: &Path, fallback: &str) -> String {
    if let Some(stem) = path.file_stem().and_then(|value| value.to_str())
        && !stem.trim().is_empty()
    {
        return stem.trim().to_string();
    }
    if let Some(name) = path.file_name().and_then(|value| value.to_str())
        && !name.trim().is_empty()
    {
        return name.trim().to_string();
    }
    fallback.to_string()
}
