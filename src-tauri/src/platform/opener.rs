//! 平台能力：在系统文件管理器中打开目录、用默认浏览器打开外部链接。业务层只传路径或地址，不关心平台实现。

use std::path::Path;

use cogx_core::CogxError;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

/// 在系统文件管理器中打开指定目录；无窗口层（测试环境）时静默成功。
pub fn open_directory(app: Option<&AppHandle>, path: &Path) -> anyhow::Result<()> {
    let cleaned = super::paths::strip_verbatim(path);
    let path = cleaned.as_path();
    if !path.is_dir() {
        return Err(
            CogxError::not_found(format!("directory is unavailable: {}", path.display())).into(),
        );
    }
    let Some(app) = app else {
        return Ok(());
    };
    app.opener()
        .open_path(path.to_string_lossy().to_string(), None::<&str>)
        .map_err(|error| {
            CogxError::internal(format!(
                "failed to open directory {}: {error}",
                path.display()
            ))
            .into()
        })
}

/// 用系统默认程序打开文件或目录；无窗口层（测试环境）时静默成功。
pub fn open_file(app: Option<&AppHandle>, path: &Path) -> anyhow::Result<()> {
    let cleaned = super::paths::strip_verbatim(path);
    let path = cleaned.as_path();
    if !path.exists() {
        return Err(
            CogxError::not_found(format!("path is unavailable: {}", path.display())).into(),
        );
    }
    let Some(app) = app else {
        return Ok(());
    };
    app.opener()
        .open_path(path.to_string_lossy().to_string(), None::<&str>)
        .map_err(|error| {
            CogxError::internal(format!("failed to open {}: {error}", path.display())).into()
        })
}

/// 在系统文件管理器中显示并选中指定文件或目录；无窗口层（测试环境）时静默成功。
pub fn reveal_in_file_manager(app: Option<&AppHandle>, path: &Path) -> anyhow::Result<()> {
    let cleaned = super::paths::strip_verbatim(path);
    let path = cleaned.as_path();
    if !path.exists() {
        return Err(
            CogxError::not_found(format!("path is unavailable: {}", path.display())).into(),
        );
    }
    if app.is_none() {
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        let mut command = std::process::Command::new("explorer");
        command.arg(format!("/select,{}", path.display()));
        crate::platform::process::hide_console_window(&mut command);
        command.spawn().map_err(|error| {
            anyhow::Error::from(CogxError::internal(format!(
                "failed to reveal {} in file manager: {error}",
                path.display()
            )))
        })?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .status()
            .map_err(|error| {
                CogxError::internal(format!(
                    "failed to reveal {} in file manager: {error}",
                    path.display()
                ))
            })?;
        if !status.success() {
            return Err(CogxError::internal(format!("failed to reveal {}", path.display())).into());
        }
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        open_directory(app, target)
    }
}

/// 用系统默认浏览器打开外部链接；无窗口层（测试环境）时静默成功。
pub fn open_external_url(app: Option<&AppHandle>, url: &str) -> anyhow::Result<()> {
    let Some(app) = app else {
        return Ok(());
    };
    app.opener()
        .open_url(url.to_string(), None::<&str>)
        .map_err(|error| {
            CogxError::internal(format!("failed to open external url {url}: {error}")).into()
        })
}
