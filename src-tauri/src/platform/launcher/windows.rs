//! Windows 启动器：平台入口、启动调用与解析辅助。
//!
//! 扫描全部走系统官方接口：开始菜单与商店应用用 Known Folder + Shell COM，
//! 卸载项与 Steam 路径读注册表 API，图标用 IShellItemImageFactory，启动用 ShellExecuteExW 与
//! IApplicationActivationManager，不启动任何外部命令。

use std::path::Path;
use std::process::Command;

use cogx_core::CogxError;
use cogx_core::contract::{LauncherKind, LauncherView};
use windows::Win32::UI::Shell::SEE_MASK_FLAG_NO_UI;
use windows::Win32::UI::Shell::SEE_MASK_NOASYNC;
use windows::Win32::UI::Shell::SHELLEXECUTEINFOW;
use windows::Win32::UI::Shell::ShellExecuteExW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

use crate::platform::win_com::ComGuard;
use crate::platform::win_com::wide_null_terminated;

mod icons;
mod registry;
mod shortcuts;
mod steam;
mod uwp;

pub(super) use icons::extract_icons;
use registry::scan_registry;
use registry::steam_path;
pub(super) use shortcuts::resolve_lnk;
use steam::scan_steam;
use uwp::scan_launchers as scan_uwp_launchers;

/// 扫描 Windows 开始菜单、注册表卸载项、商店应用与 Steam 库；同目标程序由上层合并来源。
pub(super) fn scan_system() -> anyhow::Result<Vec<LauncherView>> {
    let mut launchers: Vec<LauncherView> = Vec::new();
    launchers.extend(shortcuts::scan_shortcuts()?);
    launchers.extend(scan_registry());
    launchers.extend(scan_uwp_launchers());
    launchers.extend(scan_steam(&steam_path()));
    // 开始菜单与注册表里的 explorer.exe 快捷方式与内置资源管理器重复，直接过滤。
    launchers.retain(|view| !is_builtin_duplicate(&view.target));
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

// 在安装目录顶层查找 exe：优先匹配应用名或目录名的文件，否则取第一个非辅助进程。
pub(super) fn find_exe_in_dir(dir: &Path, name: &str) -> Option<String> {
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

// 应用名称归一化：只保留小写字母与数字。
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
pub(super) fn trim_optional(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// 启动可执行文件或快捷方式；非 exe 快捷方式交给 ShellExecuteExW 走系统 Shell 打开。
pub(super) fn launch_target(
    target: &str,
    kind: LauncherKind,
    template: &str,
    path: &Path,
) -> anyhow::Result<()> {
    let args = super::build_launch_args(template, path);
    if kind == LauncherKind::Lnk && !target.to_lowercase().ends_with(".exe") {
        return shell_execute_open(target, &args);
    }
    spawn_direct(target, &args)
}

/// 直接启动可执行文件或快捷方式（不附带文件路径参数）。
pub(super) fn launch_plain(target: &str, kind: LauncherKind) -> anyhow::Result<()> {
    if kind == LauncherKind::Lnk && !target.to_lowercase().ends_with(".exe") {
        return shell_execute_open(target, &[]);
    }
    spawn_direct(target, &[])
}

/// 通过 IApplicationActivationManager 启动 Windows 商店应用。
pub(super) fn launch_uwp(app_id: &str) -> anyhow::Result<()> {
    uwp::activate(app_id)
}

// 直接创建目标进程；GUI 程序不需要控制台，保留隐藏窗口标志避免误弹黑框。
fn spawn_direct(target: &str, args: &[String]) -> anyhow::Result<()> {
    let mut command = Command::new(target);
    command.args(args);
    crate::platform::process::hide_console_window(&mut command);
    command
        .spawn()
        .map_err(|error| CogxError::internal(format!("failed to launch {target}: {error}")))?;
    Ok(())
}

/// 用 ShellExecuteExW 按系统文件关联打开快捷方式目标（支持目录、文档与 .url 等非 exe 目标）。
///
/// 微软文档：lpFile 指定目标，lpParameters 传入命令行参数，SEE_MASK_NOASYNC 保证返回前完成调用。
fn shell_execute_open(target: &str, args: &[String]) -> anyhow::Result<()> {
    let _guard = ComGuard::new()?;
    let wide_verb = wide_null_terminated("open");
    let wide_file = wide_null_terminated(target);
    let parameters = join_windows_args(args);
    let wide_params = if parameters.is_empty() {
        None
    } else {
        Some(wide_null_terminated(&parameters))
    };
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: PCWSTR(wide_verb.as_ptr()),
        lpFile: PCWSTR(wide_file.as_ptr()),
        lpParameters: match &wide_params {
            Some(buffer) => PCWSTR(buffer.as_ptr()),
            None => PCWSTR(std::ptr::null()),
        },
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }
        .map_err(|error| CogxError::internal(format!("failed to launch {target}: {error}")))?;
    Ok(())
}

// 把参数列表拼成 Windows 命令行文本，每个参数按命令行解析规则转义。
fn join_windows_args(args: &[String]) -> String {
    let mut output = String::new();
    for arg in args {
        if !output.is_empty() {
            output.push(' ');
        }
        output.push_str(&quote_windows_arg(arg));
    }
    output
}

/// 按微软《Parsing C++ command-line arguments》规则给单个参数加引号：
/// 含空白或引号时用双引号包裹；引号前与结尾的连续反斜杠按规则翻倍。
fn quote_windows_arg(arg: &str) -> String {
    let needs_quotes = arg.is_empty() || arg.chars().any(|ch| ch.is_whitespace() || ch == '"');
    if !needs_quotes {
        return arg.to_string();
    }
    let mut output = String::new();
    output.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
            continue;
        }
        if ch == '"' {
            // 引号前有 n 个反斜杠时输出 2n+1 个：前 2n 个还原为字面反斜杠，最后一个转义引号。
            for _ in 0..backslashes * 2 + 1 {
                output.push('\\');
            }
            output.push('"');
            backslashes = 0;
            continue;
        }
        for _ in 0..backslashes {
            output.push('\\');
        }
        backslashes = 0;
        output.push(ch);
    }
    // 结尾反斜杠翻倍，避免与收尾引号组成转义序列。
    for _ in 0..backslashes * 2 {
        output.push('\\');
    }
    output.push('"');
    output
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::join_windows_args;
    use super::quote_windows_arg;

    // 覆盖：普通参数原样输出，含空白、引号与结尾反斜杠的参数按 CommandLineToArgvW 规则转义。
    #[test]
    fn quotes_windows_command_line_arguments() {
        assert_eq!(quote_windows_arg("--flag"), "--flag");
        assert_eq!(quote_windows_arg("a b"), "\"a b\"");
        assert_eq!(quote_windows_arg(""), "\"\"");
        assert_eq!(quote_windows_arg("a\"b"), "\"a\\\"b\"");
        assert_eq!(quote_windows_arg("C:\\dir\\"), "C:\\dir\\");
        assert_eq!(quote_windows_arg("C:\\a b\\"), "\"C:\\a b\\\\\"");
        assert_eq!(
            join_windows_args(&["--new-window".to_string(), "a b".to_string()]),
            "--new-window \"a b\""
        );
    }
}
