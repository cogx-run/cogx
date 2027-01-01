//! 平台能力：内置启动器（文件管理器、终端）打开目录或文件。
//!
//! 业务层只传启动器标识与路径；文件路径由文件管理器定位选中，终端定位到文件所在目录。

use std::path::Path;
#[cfg(not(target_os = "macos"))]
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

// 打开系统终端并定位到工作区目录。
fn launch_terminal(path: &Path) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        // CreateProcess 官方标志：新进程使用独立控制台窗口（调试态父进程自带控制台时同样弹新窗）。
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        // 优先 Windows Terminal（官方 CLI：-d 指定起始目录）；未安装时退回系统命令提示符。
        let mut terminal = Command::new("wt.exe");
        terminal.arg("-d").arg(path);
        if terminal.spawn().is_ok() {
            return Ok(());
        }
        let change_dir = format!("cd /d \"{}\"", path.display());
        let mut shell = Command::new("cmd.exe");
        shell.args(["/K", &change_dir]);
        shell.creation_flags(CREATE_NEW_CONSOLE);
        shell
            .spawn()
            .map_err(|error| CogxError::internal(format!("failed to launch terminal: {error}")))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        // Apple AppKit：按 bundle 标识定位 Terminal.app，再以目录作为文档用 NSWorkspace 打开。
        let launched =
            crate::platform::mac_app::open_documents_with_bundle("com.apple.Terminal", &[path])?;
        match launched {
            Some(true) => Ok(()),
            _ => Err(CogxError::not_found("Terminal is not available").into()),
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // 优先使用环境变量 TERMINAL，随后尝试各发行版常见的系统终端组件；
        // 用子进程当前工作目录定位到目标目录，不依赖各终端私有的目录参数。
        let mut candidates: Vec<String> = Vec::new();
        if let Ok(terminal) = std::env::var("TERMINAL") {
            let trimmed = terminal.trim();
            if !trimmed.is_empty() {
                candidates.push(trimmed.to_string());
            }
        }
        for name in [
            "x-terminal-emulator",
            "gnome-terminal",
            "konsole",
            "xfce4-terminal",
            "kitty",
            "alacritty",
            "foot",
            "xterm",
        ] {
            if !candidates.iter().any(|item| item == name) {
                candidates.push(name.to_string());
            }
        }
        let mut last_error: Option<String> = None;
        for candidate in candidates {
            let mut command = Command::new(&candidate);
            command.current_dir(path);
            match command.spawn() {
                Ok(_) => return Ok(()),
                Err(error) => last_error = Some(format!("{candidate}: {error}")),
            }
        }
        let detail = last_error.unwrap_or_default();
        Err(CogxError::not_found(format!("no terminal emulator is available: {detail}")).into())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
    {
        let _ = path;
        Err(CogxError::new(ErrorCode::NotSupported, "terminal is not supported").into())
    }
}
