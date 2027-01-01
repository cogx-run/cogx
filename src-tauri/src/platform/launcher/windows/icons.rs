//! Windows 启动器图标提取：一次 PowerShell 调用批量从 exe 提取 PNG 并回填图标路由。

use std::path::Path;

use cogx_core::contract::{LauncherKind, LauncherView};
use serde::Serialize;

use super::super::launcher_icon_route;
use super::run_powershell;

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
pub(crate) fn extract_icons(launchers: &mut [LauncherView], icons_dir: &Path) {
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
