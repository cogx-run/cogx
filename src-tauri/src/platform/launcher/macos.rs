//! macOS 启动器扫描：`/Applications`、`~/Applications` 与 Steam 库。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use objc2_app_kit::NSBitmapImageFileType;
use objc2_app_kit::NSBitmapImageRep;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::NSDictionary;
use objc2_foundation::NSString;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::{LauncherKind, LauncherSource, LauncherView};

use super::ResolvedShortcut;
use super::build_template_args;
use super::infer_capabilities;
use super::launcher_icon_route;
use super::normalize_target_key;
use super::parse_acf_value;
use super::parse_vdf_paths;
use super::stable_hash;

/// 扫描应用程序目录与 Steam 游戏库。
pub(super) fn scan_system() -> anyhow::Result<Vec<LauncherView>> {
    let mut launchers: Vec<LauncherView> = Vec::new();
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    scan_apps_dir(
        Path::new("/Applications"),
        2,
        LauncherSource::Applications,
        &mut launchers,
        &mut index,
    );
    if let Ok(home) = std::env::var("HOME") {
        let home_dir = PathBuf::from(home);
        scan_apps_dir(
            &home_dir.join("Applications"),
            2,
            LauncherSource::Applications,
            &mut launchers,
            &mut index,
        );
        let steam_root = home_dir
            .join("Library")
            .join("Application Support")
            .join("Steam");
        scan_steam(&steam_root, &mut launchers, &mut index);
    }
    Ok(launchers)
}

// 追加一条应用启动器：按真实路径去重，重复时合并来源并补齐缺失信息。
fn push_app(
    output: &mut Vec<LauncherView>,
    index: &mut BTreeMap<String, usize>,
    view: LauncherView,
) {
    let key = app_path_key(&view.target);
    if let Some(&position) = index.get(&key) {
        cogx_core::launcher::merge_launcher(&mut output[position], view);
        return;
    }
    index.insert(key, output.len());
    output.push(view);
}

// 应用去重键：优先取解析符号链接后的真实路径，解析失败退回目标文本归一化。
fn app_path_key(target: &str) -> String {
    match cogx_fs::canonicalize(Path::new(target)) {
        Ok(path) => normalize_target_key(&path.to_string_lossy()),
        Err(_) => normalize_target_key(target),
    }
}

// 递归扫描目录下的 .app 应用包，深度由 depth 限制。
fn scan_apps_dir(
    dir: &Path,
    depth: usize,
    source: LauncherSource,
    output: &mut Vec<LauncherView>,
    index: &mut BTreeMap<String, usize>,
) {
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
                push_app(output, index, view);
            }
            continue;
        }
        if depth > 0 {
            scan_apps_dir(&path, depth - 1, source, output, index);
        }
    }
}

// 把单个 .app 应用包转成启动器记录。
fn app_launcher(path: &Path, file_name: &str, source: LauncherSource) -> Option<LauncherView> {
    let target = path.to_string_lossy().to_string();
    let lower = file_name.to_lowercase();
    let stem = if lower.ends_with(".app") {
        file_name
            .get(..file_name.len().saturating_sub(4))
            .unwrap_or(file_name)
    } else {
        file_name
    };
    let name = stem.trim().to_string();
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
        sources: vec![source],
        kind: LauncherKind::App,
        open_directory,
        open_files,
        publisher: None,
        version: None,
        install_dir: None,
    })
}

// 扫描 Steam 游戏库：解析 libraryfolders.vdf 与 appmanifest 中的 .app 应用包。
fn scan_steam(root: &Path, output: &mut Vec<LauncherView>, index: &mut BTreeMap<String, usize>) {
    let mut libraries: Vec<PathBuf> = Vec::new();
    let mut library_keys: Vec<String> = Vec::new();
    if root.is_dir() {
        libraries.push(root.to_path_buf());
        library_keys.push(normalize_target_key(&root.to_string_lossy()));
    }
    let vdf = root.join("steamapps").join("libraryfolders.vdf");
    if let Some(text) = super::read_text_optional(&vdf) {
        for path in parse_vdf_paths(&text) {
            let library = PathBuf::from(path);
            let key = normalize_target_key(&library.to_string_lossy());
            if library_keys.iter().any(|item| item == &key) {
                continue;
            }
            library_keys.push(key);
            libraries.push(library);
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
            push_app(
                output,
                index,
                LauncherView {
                    launcher_id: format!("scan.{}", stable_hash(&normalize_target_key(&target))),
                    name,
                    icon: None,
                    target,
                    args: String::new(),
                    sources: vec![LauncherSource::Steam],
                    kind: LauncherKind::App,
                    open_directory,
                    open_files,
                    publisher: None,
                    version: None,
                    install_dir: Some(app_dir.to_string_lossy().to_string()),
                },
            );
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
        let trimmed = template.trim();
        let mut documents: Vec<&Path> = Vec::new();
        let mut arguments: Vec<String> = Vec::new();
        if trimmed.is_empty() {
            documents.push(path);
        } else if trimmed.contains("{path}") {
            // 模板自带路径占位符：路径只经启动参数传给应用，不再重复作为待打开文档。
            arguments = build_template_args(trimmed, path);
        } else {
            // 模板只提供附加参数：路径照常作为待打开文档，参数中不再追加路径。
            documents.push(path);
            arguments = build_template_args(trimmed, path);
        }
        let launched =
            crate::platform::mac_app::open_application(Path::new(target), &documents, &arguments)?;
        if !launched {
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

/// 直接启动 .app 应用包或可执行文件（不附带文件路径参数）。
pub(super) fn launch_plain(target: &str, kind: LauncherKind) -> anyhow::Result<()> {
    if kind == LauncherKind::App {
        let launched = crate::platform::mac_app::open_application(Path::new(target), &[], &[])?;
        if !launched {
            return Err(CogxError::not_found(format!("{target} is not available")).into());
        }
        return Ok(());
    }
    Command::new(target)
        .spawn()
        .map_err(|error| CogxError::internal(format!("failed to launch {target}: {error}")))?;
    Ok(())
}

/// 为 .app 应用包提取图标并缓存为 PNG（NSWorkspace.iconForFile 取系统图标），成功时写入宿主图标路由。
pub(super) fn extract_icons(launchers: &mut [LauncherView], icons_dir: &Path) {
    if cogx_fs::create_dir_all(icons_dir).is_err() {
        return;
    }
    let workspace = NSWorkspace::sharedWorkspace();
    for launcher in launchers.iter_mut() {
        if launcher.kind != LauncherKind::App {
            continue;
        }
        let Some(png) = app_icon_png(&workspace, &launcher.target) else {
            continue;
        };
        let out = icons_dir.join(format!("{}.png", launcher.launcher_id));
        if cogx_fs::write(&out, &png).is_err() {
            continue;
        }
        launcher.icon = Some(launcher_icon_route(&launcher.launcher_id));
    }
}

// 通过 NSWorkspace 取应用图标，转 TIFF 后用 NSBitmapImageRep 编码为 PNG。
fn app_icon_png(workspace: &NSWorkspace, target: &str) -> Option<Vec<u8>> {
    let path = NSString::from_str(target);
    let image = workspace.iconForFile(&path);
    let tiff = image.TIFFRepresentation()?;
    let bitmap = NSBitmapImageRep::imageRepWithData(&tiff)?;
    let properties = NSDictionary::new();
    let data = unsafe {
        bitmap.representationUsingType_properties(NSBitmapImageFileType::PNG, &properties)
    }?;
    Some(data.to_vec())
}
