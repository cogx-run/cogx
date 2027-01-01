//! 平台能力：系统原生提示与平台基线检测，不依赖 WebView，可在窗口创建前和渲染崩溃后使用。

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
    // Apple Foundation：NSProcessInfo.operatingSystemVersion 返回当前系统主/次/补丁版本。
    let version = objc2_foundation::NSProcessInfo::processInfo().operatingSystemVersion();
    if version.majorVersion < 26 {
        let version_text = format!(
            "{}.{}.{}",
            version.majorVersion, version.minorVersion, version.patchVersion
        );
        return Err(crate::i18n::text_with(
            language,
            "startup.platform.macosTooOld",
            &[("version", version_text.as_str())],
        ));
    }
    Ok(())
}

/// Windows 准入基线：Windows 10 22H2（构建号 19045）及以上。
#[cfg(target_os = "windows")]
pub fn check_platform_baseline(language: cogx_core::contract::UiLanguage) -> Result<(), String> {
    // 微软文档：RtlGetVersion 返回内核真实版本，不受进程清单里的兼容性版本声明影响。
    let mut info = windows::Win32::System::SystemInformation::OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<
            windows::Win32::System::SystemInformation::OSVERSIONINFOW,
        >() as u32,
        ..Default::default()
    };
    let status = unsafe { windows::Wdk::System::SystemServices::RtlGetVersion(&mut info) };
    if status.0 < 0 {
        let message = format!("RtlGetVersion failed: {status:?}");
        return Err(crate::i18n::text_with(
            language,
            "startup.platform.windowsReadFailed",
            &[("error", message.as_str())],
        ));
    }
    let build = info.dwBuildNumber;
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
