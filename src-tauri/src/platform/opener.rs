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

/// 用系统「打开方式」对话框选择程序打开文件；Windows 调用官方 SHOpenWithDialog，其它平台回退默认程序。
pub fn open_file_with_dialog(app: Option<&AppHandle>, path: &Path) -> anyhow::Result<()> {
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
        use windows::Win32::UI::Shell::OAIF_ALLOW_REGISTRATION;
        use windows::Win32::UI::Shell::OAIF_EXEC;
        use windows::Win32::UI::Shell::OPENASINFO;
        use windows::Win32::UI::Shell::SHOpenWithDialog;
        use windows::core::PCWSTR;

        let _guard = crate::platform::win_com::ComGuard::new()?;
        let wide = crate::platform::win_com::wide_null_terminated(&path.to_string_lossy());
        let info = OPENASINFO {
            pcszFile: PCWSTR(wide.as_ptr()),
            pcszClass: PCWSTR::null(),
            oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC,
        };
        // 微软文档：SHOpenWithDialog 弹出系统「打开方式」对话框，由用户选择编辑器后执行打开。
        unsafe { SHOpenWithDialog(None, &info) }.map_err(|error| {
            CogxError::internal(format!(
                "failed to open with dialog {}: {error}",
                path.display()
            ))
            .into()
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        open_file(app, path)
    }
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
        use windows::Win32::UI::Shell::Common::ITEMIDLIST;
        use windows::Win32::UI::Shell::ILCreateFromPathW;
        use windows::Win32::UI::Shell::ILFree;
        use windows::Win32::UI::Shell::SHOpenFolderAndSelectItems;
        use windows::core::PCWSTR;

        let _guard = crate::platform::win_com::ComGuard::new()?;
        let wide = crate::platform::win_com::wide_null_terminated(&path.to_string_lossy());
        let pidl = unsafe { ILCreateFromPathW(PCWSTR(wide.as_ptr())) };
        if pidl.is_null() {
            return Err(CogxError::internal(format!(
                "failed to resolve shell item for {}",
                path.display()
            ))
            .into());
        }
        // 微软文档：pidlFolder 传完整 PIDL 且 cidl 为 0 时，打开父文件夹并选中该项。
        let result = unsafe { SHOpenFolderAndSelectItems(pidl, None, 0) };
        unsafe { ILFree(Some(pidl as *const ITEMIDLIST)) };
        result.map_err(|error| {
            anyhow::Error::from(CogxError::internal(format!(
                "failed to reveal {} in file manager: {error}",
                path.display()
            )))
        })?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSWorkspace;
        use objc2_foundation::NSArray;
        use objc2_foundation::NSString;
        use objc2_foundation::NSURL;

        let path_text = path.to_string_lossy();
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path_text));
        let urls = NSArray::from_slice(&[&*url]);
        // Apple AppKit：activateFileViewerSelectingURLs 在 Finder 中显示并选中给定文件。
        NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&urls);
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
