//! Windows 启动器扫描：开始菜单快捷方式、UWP 应用、注册表卸载项与 Steam 库。

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use cogx_core::CogxError;
use cogx_core::contract::{LauncherKind, LauncherSource, LauncherView};
use serde::Deserialize;
use serde::Serialize;

use super::ResolvedShortcut;
use super::clean_icon;
use super::expand_env_vars;
use super::infer_capabilities;
use super::launcher_icon_route;
use super::normalize_target_key;
use super::stable_hash;

mod steam;

use steam::scan_steam;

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
pub(super) fn scan_system() -> anyhow::Result<Vec<LauncherView>> {
    let mut launchers: Vec<LauncherView> = Vec::new();
    let Some(text) = run_powershell(SCAN_SCRIPT) else {
        return Err(CogxError::internal("failed to run system app scan script").into());
    };
    let output: ScanOutput = serde_json::from_str(&text)
        .map_err(|error| CogxError::internal(format!("invalid system app scan output: {error}")))?;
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
    // 开始菜单与注册表里的 explorer.exe 快捷方式与内置资源管理器重复，直接过滤。
    merged.retain(|_, view| !is_builtin_duplicate(&view.target));
    // Steam 游戏可能已由注册表卸载项收录，按目标路径去重后再合并。
    for view in scan_steam(&output.steam_path) {
        let key = normalize_target_key(&view.target);
        merged.entry(key).or_insert(view);
    }
    launchers.extend(merged.into_values());
    Ok(launchers)
}

// 判断目标是否为系统自带的资源管理器，避免与内置启动器重复。
fn is_builtin_duplicate(target: &str) -> bool {
    Path::new(target)
        .file_name()
        .and_then(|value| value.to_str())
        .map(|name| name.eq_ignore_ascii_case("explorer.exe"))
        .unwrap_or(false)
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

// 应用名称归一化：小写并去掉空格、连字符、下划线与点。
pub(super) fn normalize_name_key(text: &str) -> String {
    let mut output = String::new();
    for ch in text.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            output.push(ch);
        }
    }
    output
}

// 判断 exe 名称是否属于卸载、更新、崩溃上报等辅助进程。
pub(super) fn skip_helper_exe(stem: &str) -> bool {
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

/// 直接启动可执行文件或快捷方式（不附带文件路径参数）。
pub(super) fn launch_plain(target: &str, kind: LauncherKind) -> anyhow::Result<()> {
    let lower = target.to_lowercase();
    if kind == LauncherKind::Lnk && !lower.ends_with(".exe") {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]).arg(target);
        crate::platform::process::hide_console_window(&mut command);
        command
            .spawn()
            .map_err(|error| CogxError::internal(format!("failed to launch {target}: {error}")))?;
        return Ok(());
    }
    let mut command = Command::new(target);
    crate::platform::process::hide_console_window(&mut command);
    command
        .spawn()
        .map_err(|error| CogxError::internal(format!("failed to launch {target}: {error}")))?;
    Ok(())
}

// 图标提取任务：目标 exe 与输出 PNG 路径。
#[derive(Debug, Serialize)]
struct IconJob {
    path: String,
    out: String,
}

// 一次 PowerShell 调用批量提取图标并保存为 PNG。
const ICON_SCRIPT: &str = r##"
$ErrorActionPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.Drawing
$jobs = Get-Content -LiteralPath '{jobs}' -Raw -Encoding UTF8 | ConvertFrom-Json
foreach ($job in $jobs) {
  try {
    $icon = [System.Drawing.Icon]::ExtractAssociatedIcon([string]$job.path)
    if ($icon -ne $null) {
      $bitmap = $icon.ToBitmap()
      $bitmap.Save([string]$job.out, [System.Drawing.Imaging.ImageFormat]::Png)
      $bitmap.Dispose()
      $icon.Dispose()
    }
  } catch {}
}
"##;

/// 为扫描或手动添加的启动器批量提取应用图标并缓存为 PNG，成功时把 icon 写成宿主图标路由。
pub(super) fn extract_icons(launchers: &mut [LauncherView], icons_dir: &Path) {
    if cogx_fs::create_dir_all(icons_dir).is_err() {
        return;
    }
    let mut jobs: Vec<IconJob> = Vec::new();
    let mut targets: Vec<(String, String)> = Vec::new();
    for launcher in launchers.iter() {
        if !matches!(launcher.kind, LauncherKind::Exe | LauncherKind::Lnk) {
            continue;
        }
        let target = launcher.target.trim();
        if !target.to_lowercase().ends_with(".exe") || !Path::new(target).is_file() {
            continue;
        }
        let out = icons_dir.join(format!("{}.png", launcher.launcher_id));
        jobs.push(IconJob {
            path: target.to_string(),
            out: out.to_string_lossy().to_string(),
        });
        targets.push((
            launcher.launcher_id.clone(),
            out.to_string_lossy().to_string(),
        ));
    }
    if jobs.is_empty() {
        return;
    }
    let jobs_path = icons_dir.join("_jobs.json");
    let Ok(serialized) = serde_json::to_string(&jobs) else {
        return;
    };
    if cogx_fs::write(&jobs_path, serialized.as_bytes()).is_err() {
        return;
    }
    let escaped = jobs_path.to_string_lossy().replace('\'', "''");
    let script = ICON_SCRIPT.replace("{jobs}", &escaped);
    let _ = run_powershell(&script);
    let _ = cogx_fs::remove_file(&jobs_path);
    for launcher in launchers.iter_mut() {
        let Some((_, out)) = targets
            .iter()
            .find(|(launcher_id, _)| launcher_id == &launcher.launcher_id)
        else {
            continue;
        };
        let ok = cogx_fs::metadata(Path::new(out))
            .map(|metadata| metadata.len() > 0)
            .unwrap_or(false);
        if ok {
            launcher.icon = Some(launcher_icon_route(&launcher.launcher_id));
        }
    }
}
