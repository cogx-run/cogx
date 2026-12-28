//! 平台能力：系统剪贴板读写，供源码导入与 AI 助手提示词复制使用。
//!
//! Windows 通过 PowerShell 读写（无需管理员权限）；macOS 使用 pbcopy/pbpaste；Linux 尽力尝试 wl/xclip/xsel。

use crate::platform::clipboard::imp::read_content;
use crate::platform::clipboard::imp::write_content;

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

/// 把纯文本写入系统剪贴板，覆盖当前内容。
pub fn write_clipboard(text: &str) -> anyhow::Result<()> {
    write_content(text)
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

    // 用临时 UTF-8 文件 + PowerShell Set-Clipboard 写入，避免命令行长度限制与中文编码问题。
    pub(super) fn write_content(text: &str) -> anyhow::Result<()> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let path =
            std::env::temp_dir().join(format!("cogx-clipboard-{}-{nanos}.txt", std::process::id()));
        std::fs::write(&path, text)?;
        let escaped = path.to_string_lossy().replace('\'', "''");
        let script = format!(
            "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $t = [System.IO.File]::ReadAllText('{escaped}', [System.Text.Encoding]::UTF8); Set-Clipboard -Value $t"
        );
        let mut command = Command::new("powershell");
        command.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
        crate::platform::process::hide_console_window(&mut command);
        let output = command.output();
        let _ = std::fs::remove_file(&path);
        let output =
            output.map_err(|error| anyhow::anyhow!("failed to run powershell: {error}"))?;
        if !output.status.success() {
            let message = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow::anyhow!(
                "failed to write clipboard via powershell: {}",
                message.trim()
            ));
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::io::Write;
    use std::process::Command;
    use std::process::Stdio;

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

    pub(super) fn write_content(text: &str) -> anyhow::Result<()> {
        let mut child = Command::new("pbcopy")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|error| anyhow::anyhow!("failed to spawn pbcopy: {error}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(text.as_bytes())?;
        }
        let status = child.wait()?;
        if !status.success() {
            return Err(anyhow::anyhow!("pbcopy failed: {status}"));
        }
        Ok(())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::io::Write;
    use std::process::Command;
    use std::process::Stdio;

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

    pub(super) fn write_content(text: &str) -> anyhow::Result<()> {
        let candidates: [(&str, &[&str]); 3] = [
            ("wl-copy", &[]),
            ("xclip", &["-selection", "clipboard"]),
            ("xsel", &["--clipboard", "--input"]),
        ];
        let mut last_error: Option<String> = None;
        for (command, args) in candidates {
            let spawned = Command::new(command)
                .args(args)
                .stdin(Stdio::piped())
                .spawn();
            let mut child = match spawned {
                Ok(value) => value,
                Err(_) => continue,
            };
            if let Some(mut stdin) = child.stdin.take()
                && let Err(error) = stdin.write_all(text.as_bytes())
            {
                last_error = Some(format!("{command} stdin write failed: {error}"));
                continue;
            }
            match child.wait() {
                Ok(status) if status.success() => return Ok(()),
                Ok(status) => last_error = Some(format!("{command} failed: {status}")),
                Err(error) => last_error = Some(format!("{command} wait failed: {error}")),
            }
        }
        Err(anyhow::anyhow!(
            "no available clipboard writer on this system{}",
            last_error
                .map(|value| format!(": {value}"))
                .unwrap_or_default()
        ))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
mod imp {
    use super::ClipboardContent;

    pub(super) fn read_content() -> anyhow::Result<ClipboardContent> {
        Ok(ClipboardContent::default())
    }

    pub(super) fn write_content(_text: &str) -> anyhow::Result<()> {
        Err(anyhow::anyhow!(
            "clipboard writing is not supported on this platform"
        ))
    }
}
