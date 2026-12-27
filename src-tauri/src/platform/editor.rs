//! 平台能力：用系统已安装的外部编辑器打开工作区目录。业务层只传编辑器与路径。

use std::path::Path;

use cogx_core::contract::ExternalEditor;

/// 按当前平台启动外部编辑器打开指定目录。
pub fn launch_external_editor(editor: ExternalEditor, path: &Path) -> anyhow::Result<()> {
    imp::launch(editor, path)
}

#[cfg(target_os = "macos")]
mod imp {
    use std::path::Path;

    use cogx_core::CogxError;
    use cogx_core::contract::ExternalEditor;

    /// macOS 走 `open -a` 按应用名启动。
    pub(super) fn launch(editor: ExternalEditor, path: &Path) -> anyhow::Result<()> {
        let app_name = match editor {
            ExternalEditor::Vscode => "Visual Studio Code",
            ExternalEditor::Cursor => "Cursor",
        };
        let status = std::process::Command::new("open")
            .arg("-a")
            .arg(app_name)
            .arg(path)
            .status()
            .map_err(|error| {
                CogxError::internal(format!(
                    "failed to launch external editor {app_name}: {error}"
                ))
            })?;
        if !status.success() {
            return Err(CogxError::internal(format!(
                "external editor {app_name} is not available"
            ))
            .into());
        }
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use std::path::Path;

    use cogx_core::CogxError;
    use cogx_core::contract::ExternalEditor;

    /// Windows 走 `cmd /C` 启动编辑器命令。
    pub(super) fn launch(editor: ExternalEditor, path: &Path) -> anyhow::Result<()> {
        let command = editor.command();
        let mut child = std::process::Command::new("cmd");
        child.args(["/C", command]).arg(path);
        crate::platform::process::hide_console_window(&mut child);
        child.spawn().map_err(|error| {
            CogxError::internal(format!(
                "failed to launch external editor {command}: {error}"
            ))
        })?;
        Ok(())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::path::Path;

    use cogx_core::CogxError;
    use cogx_core::contract::ExternalEditor;

    /// Linux 直接调用编辑器命令。
    pub(super) fn launch(editor: ExternalEditor, path: &Path) -> anyhow::Result<()> {
        let command = editor.command();
        std::process::Command::new(command)
            .arg(path)
            .spawn()
            .map_err(|error| {
                CogxError::internal(format!(
                    "failed to launch external editor {command}: {error}"
                ))
            })?;
        Ok(())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", unix)))]
mod imp {
    use std::path::Path;

    use cogx_core::CogxError;
    use cogx_core::contract::ErrorCode;
    use cogx_core::contract::ExternalEditor;

    /// 其它平台不支持外部编辑器，直接返回 NOT_SUPPORTED。
    pub(super) fn launch(_editor: ExternalEditor, _path: &Path) -> anyhow::Result<()> {
        Err(CogxError::new(
            ErrorCode::NotSupported,
            "external editor is not supported on this platform",
        )
        .into())
    }
}
