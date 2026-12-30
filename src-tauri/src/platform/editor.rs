//! 平台能力：按工作区设置的程序标识打开目录（资源管理器、编辑器、终端）。
//!
//! 业务层只传程序标识与路径；缺失程序统一返回错误，由前端左下角提示。

use std::path::Path;
use std::process::Command;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use tauri::AppHandle;

/// 按程序标识打开工作区目录；未知标识或程序缺失返回错误。
pub fn launch_workspace_app(
    app: Option<&AppHandle>,
    app_id: &str,
    path: &Path,
) -> anyhow::Result<()> {
    if !path.is_dir() {
        return Err(
            CogxError::not_found(format!("directory is unavailable: {}", path.display())).into(),
        );
    }
    match app_id {
        "explorer" => {
            // 文件路径改为在系统文件管理器中打开其所在目录。
            if path.is_dir() {
                crate::platform::opener::open_directory(app, path)
            } else {
                let parent = path.parent().unwrap_or(path);
                crate::platform::opener::open_directory(app, parent)
            }
        }
        "vscode" => launch_editor("code", "Visual Studio Code", path),
        "cursor" => launch_editor("cursor", "Cursor", path),
        "obsidian" => open_obsidian(app, path),
        "terminal" => launch_terminal(path),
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

// 按平台启动编辑器；macOS 走 `open -a` 按应用名，其余平台检查命令后直接启动。
fn launch_editor(command: &str, app_name: &str, path: &Path) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        let _ = command;
        let status = Command::new("open")
            .args(["-a", app_name])
            .arg(path)
            .status()
            .map_err(|error| {
                CogxError::internal(format!("failed to launch {app_name}: {error}"))
            })?;
        if !status.success() {
            return Err(CogxError::not_found(format!("{app_name} is not installed")).into());
        }
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        if !command_exists(command) {
            return Err(CogxError::not_found(format!("{app_name} is not installed")).into());
        }
        let mut child = Command::new("cmd");
        child.args(["/C", command]).arg(path);
        crate::platform::process::hide_console_window(&mut child);
        child.spawn().map_err(|error| {
            CogxError::internal(format!("failed to launch {app_name}: {error}"))
        })?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if !command_exists(command) {
            return Err(CogxError::not_found(format!("{app_name} is not installed")).into());
        }
        Command::new(command).arg(path).spawn().map_err(|error| {
            CogxError::internal(format!("failed to launch {app_name}: {error}"))
        })?;
        Ok(())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
    {
        let _ = (command, app_name, path);
        Err(CogxError::new(
            ErrorCode::NotSupported,
            "external editor is not supported on this platform",
        )
        .into())
    }
}

// 通过 obsidian:// 协议让 Obsidian 打开指定目录；未安装时由系统忽略。
fn open_obsidian(app: Option<&AppHandle>, path: &Path) -> anyhow::Result<()> {
    let encoded = percent_encode_path(&path.to_string_lossy());
    let url = format!("obsidian://open?path={encoded}");
    crate::platform::opener::open_external_url(app, url.as_str())
}

// 仅保留非保留字符，其余按 UTF-8 字节做百分号编码；用于拼接 URI 查询参数。
fn percent_encode_path(text: &str) -> String {
    let mut output = String::new();
    for byte in text.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            output.push(ch);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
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

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::percent_encode_path;

    // 覆盖：路径按 UTF-8 字节做百分号编码，非保留字符原样保留。
    #[test]
    fn percent_encodes_path_for_uri() {
        assert_eq!(percent_encode_path("/a b/c"), "%2Fa%20b%2Fc");
        assert_eq!(percent_encode_path("C:\\x"), "C%3A%5Cx");
    }
}
