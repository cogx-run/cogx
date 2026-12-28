//! 平台能力：读取系统剪贴板中的文件列表与文本，供源码导入使用。
//!
//! Windows 通过 PowerShell 读取（无需管理员权限）；macOS 读取文本；其它平台尽力而为。

use crate::platform::clipboard::imp::read_content;

/// 剪贴板读取结果：文件路径列表与纯文本内容。
#[derive(Debug, Clone, Default)]
pub struct ClipboardContent {
    /// 剪贴板中复制的文件或目录绝对路径。
    pub paths: Vec<String>,
    /// 剪贴板中的文本（HTML 或源码片段）。
    pub text: String,
}

/// 读取系统剪贴板内容。
pub fn read_clipboard() -> anyhow::Result<ClipboardContent> {
    read_content()
}

#[cfg(target_os = "windows")]
mod imp {
    use std::process::Command;

    use super::ClipboardContent;

    // 运行 PowerShell 脚本并返回 UTF-8 标准输出；失败返回空串。
    fn run_powershell(script: &str) -> String {
        let wrapped = format!("[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; {script}");
        let mut command = Command::new("powershell");
        command.args(["-NoProfile", "-NonInteractive", "-Command", &wrapped]);
        crate::platform::process::hide_console_window(&mut command);
        let Ok(output) = command.output() else {
            return String::new();
        };
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    pub(super) fn read_content() -> anyhow::Result<ClipboardContent> {
        let files_text = run_powershell(
            "Get-Clipboard -Format FileDropList -ErrorAction SilentlyContinue | ForEach-Object { $_.FullName }",
        );
        let mut paths: Vec<String> = Vec::new();
        for line in files_text.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() && std::path::Path::new(trimmed).exists() {
                paths.push(trimmed.to_string());
            }
        }
        let text = run_powershell("Get-Clipboard -Raw -ErrorAction SilentlyContinue");
        Ok(ClipboardContent { paths, text })
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::process::Command;

    use super::ClipboardContent;

    pub(super) fn read_content() -> anyhow::Result<ClipboardContent> {
        let output = Command::new("pbpaste").output();
        let text = match output {
            Ok(value) => String::from_utf8_lossy(&value.stdout).into_owned(),
            Err(_) => String::new(),
        };
        Ok(ClipboardContent {
            paths: Vec::new(),
            text,
        })
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::process::Command;

    use super::ClipboardContent;

    pub(super) fn read_content() -> anyhow::Result<ClipboardContent> {
        let candidates: [(&str, &[&str]); 2] = [
            ("wl-paste", &["--no-newline"]),
            ("xclip", &["-o", "-selection", "clipboard"]),
        ];
        for (command, args) in candidates {
            let Ok(output) = Command::new(command).args(args).output() else {
                continue;
            };
            if output.status.success() {
                return Ok(ClipboardContent {
                    paths: Vec::new(),
                    text: String::from_utf8_lossy(&output.stdout).into_owned(),
                });
            }
        }
        Ok(ClipboardContent::default())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
mod imp {
    use super::ClipboardContent;

    pub(super) fn read_content() -> anyhow::Result<ClipboardContent> {
        Ok(ClipboardContent::default())
    }
}
