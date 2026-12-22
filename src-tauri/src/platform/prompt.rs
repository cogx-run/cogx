//! 平台能力：系统原生提示与平台基线检测，不依赖 WebView，可在窗口创建前和渲染崩溃后使用。

#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::process::Command;

use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_dialog::MessageDialogKind;

/// 弹出系统原生消息框；`level` 取 `info`、`warning`、`error`，未知值按 info 处理。
pub fn show_native_alert(app: &AppHandle, title: &str, message: &str, level: &str) -> bool {
    let kind = match level {
        "warning" => MessageDialogKind::Warning,
        "error" => MessageDialogKind::Error,
        _ => MessageDialogKind::Info,
    };
    app.dialog()
        .message(message)
        .title(title)
        .kind(kind)
        .blocking_show()
}

/// 检测当前系统是否满足 CogX 准入基线；满足返回 Ok，否则返回可直接展示的原因。
#[cfg(target_os = "macos")]
pub fn check_platform_baseline() -> Result<(), String> {
    let output = Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .map_err(|error| format!("无法读取 macOS 版本：{error}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let major = text
        .trim()
        .split('.')
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or_else(|| "无法解析 macOS 版本".to_string())?;
    if major < 26 {
        return Err(format!(
            "CogX 需要 macOS 26 及以上，当前系统为 macOS {}。",
            text.trim()
        ));
    }
    Ok(())
}

/// Windows 准入基线：Windows 10 22H2（构建号 19045）及以上。
#[cfg(target_os = "windows")]
pub fn check_platform_baseline() -> Result<(), String> {
    let output = Command::new("cmd")
        .args(["/C", "ver"])
        .output()
        .map_err(|error| format!("无法读取 Windows 版本：{error}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let build = text
        .split(|ch: char| !ch.is_ascii_digit() && ch != '.')
        .find(|part| part.matches('.').count() >= 2)
        .and_then(|part| part.split('.').nth(2))
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or_else(|| "无法解析 Windows 版本".to_string())?;
    if build < 19045 {
        return Err(format!(
            "CogX 需要 Windows 10 22H2 及以上，当前系统构建号为 {build}。"
        ));
    }
    Ok(())
}

/// 其它平台（机会性支持）不设启动硬拦截。
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn check_platform_baseline() -> Result<(), String> {
    Ok(())
}
