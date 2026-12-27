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
pub fn check_platform_baseline(language: cogx_core::contract::UiLanguage) -> Result<(), String> {
    let output = Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .map_err(|error| {
            crate::i18n::text_with(
                language,
                "startup.platform.macosReadFailed",
                &[("error", error.to_string().as_str())],
            )
        })?;
    let text = String::from_utf8_lossy(&output.stdout);
    let major = text
        .trim()
        .split('.')
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or_else(|| crate::i18n::text(language, "startup.platform.macosParseFailed"))?;
    if major < 26 {
        return Err(crate::i18n::text_with(
            language,
            "startup.platform.macosTooOld",
            &[("version", text.trim())],
        ));
    }
    Ok(())
}

/// Windows 准入基线：Windows 10 22H2（构建号 19045）及以上。
#[cfg(target_os = "windows")]
pub fn check_platform_baseline(language: cogx_core::contract::UiLanguage) -> Result<(), String> {
    let mut command = Command::new("cmd");
    command.args(["/C", "ver"]);
    super::process::hide_console_window(&mut command);
    let output = command.output().map_err(|error| {
        crate::i18n::text_with(
            language,
            "startup.platform.windowsReadFailed",
            &[("error", error.to_string().as_str())],
        )
    })?;
    let text = String::from_utf8_lossy(&output.stdout);
    let build = text
        .split(|ch: char| !ch.is_ascii_digit() && ch != '.')
        .find(|part| part.matches('.').count() >= 2)
        .and_then(|part| part.split('.').nth(2))
        .and_then(|value| value.parse::<u32>().ok())
        .ok_or_else(|| crate::i18n::text(language, "startup.platform.windowsParseFailed"))?;
    if build < 19045 {
        let build_text = build.to_string();
        return Err(crate::i18n::text_with(
            language,
            "startup.platform.windowsTooOld",
            &[("build", build_text.as_str())],
        ));
    }
    Ok(())
}

/// 其它平台（机会性支持）不设启动硬拦截。
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn check_platform_baseline(_language: cogx_core::contract::UiLanguage) -> Result<(), String> {
    Ok(())
}
