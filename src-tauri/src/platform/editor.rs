//! 平台能力：内置启动器（文件管理器、终端）打开目录或文件。
//!
//! 业务层只传启动器标识与路径；文件路径由文件管理器定位选中，终端定位到文件所在目录。

use std::path::Path;
use std::process::Command;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use tauri::AppHandle;

/// 按内置启动器标识打开目录或文件；未知标识或程序缺失返回错误。
pub fn launch_workspace_app(
    app: Option<&AppHandle>,
    app_id: &str,
    path: &Path,
) -> anyhow::Result<()> {
    let cleaned = super::paths::strip_verbatim(path);
    let path = cleaned.as_path();
    if !path.exists() {
        return Err(
            CogxError::not_found(format!("path is unavailable: {}", path.display())).into(),
        );
    }
    match app_id {
        "explorer" => {
            if path.is_dir() {
                crate::platform::opener::open_directory(app, path)
            } else {
                crate::platform::opener::reveal_in_file_manager(app, path)
            }
        }
        "terminal" => {
            let directory = if path.is_dir() {
                path
            } else {
                path.parent().unwrap_or(path)
            };
            launch_terminal(directory)
        }
        other => Err(CogxError::new(
            ErrorCode::InvalidArgument,
            format!("unsupported workspace opener: {other}"),
        )
        .into()),
    }
}

// 判断命令行程序是否存在于当前系统 PATH；macOS 走 `open -a` 按应用名启动，不使用该探测。
#[cfg(any(target_os = "windows", all(unix, not(target_os = "macos"))))]
fn command_exists(command: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        let mut probe = Command::new("where");
        probe.arg(command);
        crate::platform::process::hide_console_window(&mut probe);
        probe
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Command::new("sh")
            .args(["-c", &format!("command -v {command}")])
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }
}

// 打开系统终端并定位到工作区目录。
fn launch_terminal(path: &Path) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        if command_exists("wt") {
            let mut child = Command::new("wt");
            child.arg("-d").arg(path);
            crate::platform::process::hide_console_window(&mut child);
            child.spawn().map_err(|error| {
                CogxError::internal(format!("failed to launch Windows Terminal: {error}"))
            })?;
            return Ok(());
        }
        let mut child = Command::new("cmd");
        child.args(["/C", "start", "", "cmd", "/K"]);
        let change_dir = format!("cd /d \"{}\"", path.display());
        child.arg(change_dir);
        crate::platform::process::hide_console_window(&mut child);
        child
            .spawn()
            .map_err(|error| CogxError::internal(format!("failed to launch terminal: {error}")))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let status = Command::new("open")
            .args(["-a", "Terminal"])
            .arg(path)
            .status()
            .map_err(|error| CogxError::internal(format!("failed to launch Terminal: {error}")))?;
        if !status.success() {
            return Err(CogxError::not_found("Terminal is not available").into());
        }
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let candidates: [(&str, &str); 3] = [
            ("x-terminal-emulator", "--working-directory"),
            ("gnome-terminal", "--working-directory"),
            ("konsole", "--workdir"),
        ];
        for (command, flag) in candidates {
            if !command_exists(command) {
                continue;
            }
            Command::new(command)
                .arg(flag)
                .arg(path)
                .spawn()
                .map_err(|error| {
                    CogxError::internal(format!("failed to launch terminal: {error}"))
                })?;
            return Ok(());
        }
        Err(CogxError::not_found("no terminal emulator is available").into())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
    {
        let _ = path;
        Err(CogxError::new(ErrorCode::NotSupported, "terminal is not supported").into())
    }
}
