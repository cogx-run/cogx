//! Windows 启动器扫描：开始菜单快捷方式、UWP 应用、注册表卸载项与 Steam 库。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use cogx_core::CogxError;
use cogx_core::contract::{LauncherKind, LauncherSource, LauncherView};
use serde::Deserialize;

use super::ResolvedShortcut;
use super::clean_icon;
use super::expand_env_vars;
use super::infer_capabilities;
use super::normalize_target_key;
use super::parse_acf_value;
use super::parse_vdf_paths;
use super::stable_hash;

// 一次 PowerShell 调用同时收集快捷方式、商店应用、卸载项与 Steam 路径，避免逐个进程探测。
const SCAN_SCRIPT: &str = r##"
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$shell = New-Object -ComObject WScript.Shell
$shortcuts = @()
$roots = @("$env:APPDATA\Microsoft\Windows\Start Menu\Programs", "$env:ProgramData\Microsoft\Windows\Start Menu\Programs")
foreach ($root in $roots) {
  if (Test-Path -LiteralPath $root) {
    Get-ChildItem -LiteralPath $root -Recurse -Filter *.lnk -File -ErrorAction SilentlyContinue | ForEach-Object {
      $sc = $shell.CreateShortcut($_.FullName)
      if ($sc.TargetPath) {
        $shortcuts += [pscustomobject]@{
          name = $_.BaseName
          target = [string]$sc.TargetPath
          args = [string]$sc.Arguments
          icon = [string]$sc.IconLocation
          path = $_.FullName
        }
      }
    }
  }
}
$apps = @()
Get-StartApps -ErrorAction SilentlyContinue | ForEach-Object {
  $apps += [pscustomobject]@{ name = $_.Name; app_id = $_.AppID }
}
$registry = @()
$keys = @(
  'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
  'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
  'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
)
foreach ($key in $keys) {
  Get-ItemProperty -Path $key -ErrorAction SilentlyContinue | Where-Object { $_.DisplayName -and ($_.DisplayIcon -or $_.InstallLocation) } | ForEach-Object {
    $registry += [pscustomobject]@{
      name = [string]$_.DisplayName
      icon = [string]$_.DisplayIcon
      install_dir = [string]$_.InstallLocation
      version = [string]$_.DisplayVersion
      publisher = [string]$_.Publisher
    }
  }
}
$steamPath = ''
$steamKey = Get-ItemProperty -Path 'HKCU:\Software\Valve\Steam' -ErrorAction SilentlyContinue
if ($steamKey -and $steamKey.SteamPath) { $steamPath = [string]$steamKey.SteamPath }
[pscustomobject]@{ shortcuts = $shortcuts; apps = $apps; registry = $registry; steam_path = $steamPath } | ConvertTo-Json -Depth 5 -Compress
"##;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ScanOutput {
    shortcuts: Vec<ShortcutRow>,
    apps: Vec<AppRow>,
    registry: Vec<RegistryRow>,
    steam_path: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ShortcutRow {
    name: String,
    target: String,
    args: String,
    icon: String,
    #[allow(dead_code)]
    path: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct AppRow {
    name: String,
    app_id: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct RegistryRow {
    name: String,
    icon: String,
    install_dir: String,
    version: String,
    publisher: String,
}

/// 扫描 Windows 开始菜单、UWP 应用、注册表卸载项与 Steam 库。
pub(super) fn scan_system() -> Vec<LauncherView> {
    let mut launchers: Vec<LauncherView> = Vec::new();
    let output = match run_powershell(SCAN_SCRIPT) {
        Some(text) => serde_json::from_str::<ScanOutput>(&text).unwrap_or_default(),
        None => ScanOutput::default(),
    };
    let mut merged: BTreeMap<String, LauncherView> = BTreeMap::new();
    for row in &output.shortcuts {
        if let Some(view) = shortcut_launcher(row) {
            merged
                .entry(normalize_target_key(&view.target))
                .or_insert(view);
        }
    }
    for row in &output.registry {
        let Some(view) = registry_launcher(row) else {
            continue;
        };
        let key = normalize_target_key(&view.target);
        match merged.get_mut(&key) {
            Some(existing) => {
                if existing.publisher.is_none() {
                    existing.publisher = view.publisher;
                }
                if existing.version.is_none() {
                    existing.version = view.version;
                }
                if existing.install_dir.is_none() {
                    existing.install_dir = view.install_dir;
                }
                if existing.icon.is_none() {
                    existing.icon = view.icon;
                }
            }
            None => {
                merged.insert(key, view);
            }
        }
    }
    for row in &output.apps {
        if let Some(view) = uwp_launcher(row) {
            merged.insert(format!("uwp:{}", normalize_target_key(&view.target)), view);
        }
    }
    launchers.extend(merged.into_values());
    launchers.extend(scan_steam(&output.steam_path));
    launchers
}

// 调用 PowerShell 执行扫描脚本；失败返回 None，由调用方降级为空结果。
fn run_powershell(script: &str) -> Option<String> {
    let mut command = Command::new("powershell");
    command.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ]);
    crate::platform::process::hide_console_window(&mut command);
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout)
        .trim_start_matches('\u{feff}')
        .trim()
        .to_string();
    if text.is_empty() { None } else { Some(text) }
}

// 把开始菜单快捷方式转成启动器记录；忽略卸载项与无效目标。
fn shortcut_launcher(row: &ShortcutRow) -> Option<LauncherView> {
    let target = expand_env_vars(&row.target);
    if target.is_empty() {
        return None;
    }
    let lower = target.to_lowercase();
    if lower.ends_with(".url") || lower.contains("uninstall") {
        return None;
    }
    let name = if row.name.trim().is_empty() {
        Path::new(&target).file_stem()?.to_str()?.to_string()
    } else {
        row.name.trim().to_string()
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
        icon: clean_icon(&row.icon),
        install_dir: Path::new(&target)
            .parent()
            .map(|parent| parent.to_string_lossy().to_string()),
        target,
        args: row.args.trim().to_string(),
        source: LauncherSource::StartMenu,
        kind,
        open_directory,
        open_files,
        publisher: None,
        version: None,
    })
}

// 只保留带 `!` 的商店应用 AppID，桌面应用已由快捷方式与卸载项覆盖。
fn uwp_launcher(row: &AppRow) -> Option<LauncherView> {
    let app_id = row.app_id.trim();
    let name = row.name.trim();
    if !app_id.contains('!') || name.is_empty() {
        return None;
    }
    Some(LauncherView {
        launcher_id: format!(
            "scan.{}",
            stable_hash(&format!("uwp:{}", normalize_target_key(app_id)))
        ),
        name: name.to_string(),
        icon: None,
        target: app_id.to_string(),
        args: String::new(),
        source: LauncherSource::StartMenu,
        kind: LauncherKind::Uwp,
        open_directory: false,
        open_files: Vec::new(),
        publisher: None,
        version: None,
        install_dir: None,
    })
}

// 把注册表卸载项转成启动器记录；目标优先取 DisplayIcon 指向的 exe，否则扫描安装目录。
fn registry_launcher(row: &RegistryRow) -> Option<LauncherView> {
    let name = row.name.trim();
    if name.is_empty() {
        return None;
    }
    let install_dir = expand_env_vars(&row.install_dir);
    let target = registry_target(row, &install_dir)?;
    let (open_directory, open_files) = infer_capabilities(name, &target);
    Some(LauncherView {
        launcher_id: format!("scan.{}", stable_hash(&normalize_target_key(&target))),
        name: name.to_string(),
        icon: clean_icon(&row.icon),
        target,
        args: String::new(),
        source: LauncherSource::Registry,
        kind: LauncherKind::Exe,
        open_directory,
        open_files,
        publisher: trim_optional(&row.publisher),
        version: trim_optional(&row.version),
        install_dir: trim_optional(&install_dir),
    })
}

// 解析注册表项的启动目标：优先 DisplayIcon 的 exe，其次安装目录内匹配名称的 exe。
fn registry_target(row: &RegistryRow, install_dir: &str) -> Option<String> {
    if let Some(icon) = clean_icon(&row.icon) {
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
    find_exe_in_dir(Path::new(install_dir), &row.name)
}

// 在安装目录顶层查找 exe：优先匹配应用名或目录名的文件，否则取第一个非辅助进程。
fn find_exe_in_dir(dir: &Path, name: &str) -> Option<String> {
    let entries = cogx_fs::read_dir(dir).ok()?;
    let name_key = normalize_name_key(name);
    let dir_key = dir
        .file_name()
        .and_then(|value| value.to_str())
        .map(normalize_name_key)
        .unwrap_or_default();
    let mut matches: Vec<String> = Vec::new();
    let mut fallback: Option<String> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if !extension.eq_ignore_ascii_case("exe") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if skip_helper_exe(stem) {
            continue;
        }
        let key = normalize_name_key(stem);
        if key == name_key || key == dir_key {
            matches.push(path.to_string_lossy().to_string());
        } else if fallback.is_none() {
            fallback = Some(path.to_string_lossy().to_string());
        }
    }
    matches.sort();
    matches.into_iter().next().or(fallback)
}

// 扫描 Steam 库：解析 libraryfolders.vdf 与 appmanifest，定位每个游戏的可执行文件。
fn scan_steam(steam_path: &str) -> Vec<LauncherView> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let trimmed = steam_path.trim();
    if !trimmed.is_empty() {
        roots.push(PathBuf::from(trimmed));
    }
    for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(base) = std::env::var(env_key) {
            let candidate = PathBuf::from(base).join("Steam");
            if candidate.is_dir() {
                roots.push(candidate);
            }
        }
    }
    let mut libraries: Vec<PathBuf> = Vec::new();
    for root in roots {
        push_unique_path(&mut libraries, &root);
        let vdf = root.join("steamapps").join("libraryfolders.vdf");
        let Some(text) = super::read_text_optional(&vdf) else {
            continue;
        };
        for path in parse_vdf_paths(&text) {
            push_unique_path(&mut libraries, Path::new(&path));
        }
    }
    let mut launchers: Vec<LauncherView> = Vec::new();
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
            if !app_dir.is_dir() {
                continue;
            }
            let Some(target) = find_game_exe(&app_dir, &name, &install_name) else {
                continue;
            };
            let (open_directory, open_files) = infer_capabilities(&name, &target);
            launchers.push(LauncherView {
                launcher_id: format!("scan.{}", stable_hash(&normalize_target_key(&target))),
                name,
                icon: None,
                target,
                args: String::new(),
                source: LauncherSource::Steam,
                kind: LauncherKind::Exe,
                open_directory,
                open_files,
                publisher: None,
                version: None,
                install_dir: Some(app_dir.to_string_lossy().to_string()),
            });
        }
    }
    launchers
}

// 在游戏目录内递归查找 exe（最多两层），优先匹配游戏名或安装目录名。
fn find_game_exe(dir: &Path, name: &str, install_name: &str) -> Option<String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    collect_exe_files(dir, 2, &mut candidates);
    let name_key = normalize_name_key(name);
    let dir_key = normalize_name_key(install_name);
    let mut matches: Vec<String> = Vec::new();
    let mut fallback: Option<String> = None;
    for path in candidates {
        let stem = path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if skip_helper_exe(stem) {
            continue;
        }
        let key = normalize_name_key(stem);
        if key == name_key || key == dir_key {
            matches.push(path.to_string_lossy().to_string());
        } else if fallback.is_none() {
            fallback = Some(path.to_string_lossy().to_string());
        }
    }
    matches.sort();
    matches.into_iter().next().or(fallback)
}

// 递归收集目录内的 exe 文件；depth 为剩余层数。
fn collect_exe_files(dir: &Path, depth: usize, output: &mut Vec<PathBuf>) {
    let entries = match cogx_fs::read_dir(dir) {
        Ok(value) => value,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                collect_exe_files(&path, depth - 1, output);
            }
            continue;
        }
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if extension.eq_ignore_ascii_case("exe") {
            output.push(path);
        }
    }
}

// 去重追加路径，按归一化键比较。
fn push_unique_path(list: &mut Vec<PathBuf>, path: &Path) {
    let key = normalize_target_key(&path.to_string_lossy());
    for existing in list.iter() {
        if normalize_target_key(&existing.to_string_lossy()) == key {
            return;
        }
    }
    list.push(path.to_path_buf());
}

// 应用名称归一化：小写并去掉空格、连字符、下划线与点。
fn normalize_name_key(text: &str) -> String {
    let mut output = String::new();
    for ch in text.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            output.push(ch);
        }
    }
    output
}

// 判断 exe 名称是否属于卸载、更新、崩溃上报等辅助进程。
fn skip_helper_exe(stem: &str) -> bool {
    let lower = stem.to_lowercase();
    let terms = [
        "unins",
        "uninstall",
        "update",
        "updater",
        "helper",
        "crash",
        "report",
        "redist",
        "vcredist",
        "setup",
        "install",
        "repair",
        "cleanup",
        "bugreport",
    ];
    for term in terms {
        if lower.contains(term) {
            return true;
        }
    }
    false
}

// 去空白后空串归 None。
fn trim_optional(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

// 解析 Windows .lnk 快捷方式的目标、参数与图标。
pub(super) fn resolve_lnk(path: &Path) -> ResolvedShortcut {
    let escaped = path.to_string_lossy().replace('\'', "''");
    let script = format!(
        "$s=New-Object -ComObject WScript.Shell; $sc=$s.CreateShortcut('{escaped}'); [pscustomobject]@{{target=[string]$sc.TargetPath; args=[string]$sc.Arguments; icon=[string]$sc.IconLocation}} | ConvertTo-Json -Compress"
    );
    let empty = ResolvedShortcut {
        target: String::new(),
        args: String::new(),
        icon: None,
    };
    let Some(text) = run_powershell(&script) else {
        return empty;
    };
    #[derive(Debug, Default, Deserialize)]
    #[serde(default)]
    struct LnkOutput {
        target: String,
        args: String,
        icon: String,
    }
    let parsed: LnkOutput = serde_json::from_str(&text).unwrap_or_default();
    ResolvedShortcut {
        target: parsed.target,
        args: parsed.args,
        icon: trim_optional(&parsed.icon),
    }
}

/// 启动可执行文件或快捷方式；快捷方式目标不是 exe 时交给 cmd start 处理。
pub(super) fn launch_target(
    target: &str,
    kind: LauncherKind,
    template: &str,
    path: &Path,
) -> anyhow::Result<()> {
    let args = super::build_launch_args(template, path);
    let lower = target.to_lowercase();
    if kind == LauncherKind::Lnk && !lower.ends_with(".exe") {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]).arg(target).args(&args);
        crate::platform::process::hide_console_window(&mut command);
        command
            .spawn()
            .map_err(|error| CogxError::internal(format!("failed to launch {target}: {error}")))?;
        return Ok(());
    }
    let mut command = Command::new(target);
    command.args(&args);
    crate::platform::process::hide_console_window(&mut command);
    command
        .spawn()
        .map_err(|error| CogxError::internal(format!("failed to launch {target}: {error}")))?;
    Ok(())
}

/// 通过 `shell:AppsFolder` 启动 Windows 商店应用。
pub(super) fn launch_uwp(app_id: &str) -> anyhow::Result<()> {
    let mut command = Command::new("explorer.exe");
    command.arg(format!("shell:AppsFolder\\{app_id}"));
    crate::platform::process::hide_console_window(&mut command);
    command.spawn().map_err(|error| {
        CogxError::internal(format!("failed to launch UWP app {app_id}: {error}"))
    })?;
    Ok(())
}
