//! Windows 商店应用：枚举 shell:AppsFolder，并用官方 COM 激活接口启动。

use cogx_core::CogxError;
use cogx_core::contract::LauncherKind;
use cogx_core::contract::LauncherSource;
use cogx_core::contract::LauncherView;
use windows::Win32::System::Com::CLSCTX_LOCAL_SERVER;
use windows::Win32::System::Com::CoCreateInstance;
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::UI::Shell::AO_NONE;
use windows::Win32::UI::Shell::ApplicationActivationManager;
use windows::Win32::UI::Shell::BHID_EnumItems;
use windows::Win32::UI::Shell::FOLDERID_AppsFolder;
use windows::Win32::UI::Shell::IApplicationActivationManager;
use windows::Win32::UI::Shell::IEnumShellItems;
use windows::Win32::UI::Shell::IShellItem;
use windows::Win32::UI::Shell::KF_FLAG_DEFAULT;
use windows::Win32::UI::Shell::SHGetKnownFolderItem;
use windows::Win32::UI::Shell::SIGDN;
use windows::Win32::UI::Shell::SIGDN_NORMALDISPLAY;
use windows::Win32::UI::Shell::SIGDN_PARENTRELATIVEPARSING;
use windows::core::PCWSTR;

use super::super::normalize_target_key;
use super::super::stable_hash;
use crate::platform::win_com::ComGuard;
use crate::platform::win_com::take_pwstr;
use crate::platform::win_com::wide_null_terminated;

/// 商店应用条目：显示名与 AppUserModelID（形如 PackageFamilyName!AppId）。
struct AppEntry {
    name: String,
    app_id: String,
}

/// 枚举 AppsFolder 下的商店应用并转成启动器记录；只保留带 `!` 的 AppID。
pub(super) fn scan_launchers() -> Vec<LauncherView> {
    let mut launchers: Vec<LauncherView> = Vec::new();
    for entry in scan_app_entries() {
        if let Some(view) = uwp_launcher(&entry) {
            launchers.push(view);
        }
    }
    launchers
}

/// 通过 IApplicationActivationManager::ActivateApplication 启动商店应用。
///
/// 微软文档推荐桌面程序使用该 COM 接口按 AppUserModelID 激活 UWP 应用，而不是拼接 shell 路径。
pub(super) fn activate(app_id: &str) -> anyhow::Result<()> {
    let _guard = ComGuard::new()?;
    let manager: IApplicationActivationManager =
        unsafe { CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER) }
            .map_err(|error| {
                CogxError::internal(format!(
                    "failed to create application activation manager: {error}"
                ))
            })?;
    let wide_id = wide_null_terminated(app_id);
    let empty_args = wide_null_terminated("");
    unsafe {
        manager.ActivateApplication(
            PCWSTR(wide_id.as_ptr()),
            PCWSTR(empty_args.as_ptr()),
            AO_NONE,
        )
    }
    .map_err(|error| CogxError::internal(format!("failed to launch UWP app {app_id}: {error}")))?;
    Ok(())
}

// 通过 Known Folder 的 AppsFolder 枚举开始菜单应用；系统 Get-StartApps 同样读取这个 Shell 文件夹。
fn scan_app_entries() -> Vec<AppEntry> {
    let Ok(_guard) = ComGuard::new() else {
        return Vec::new();
    };
    let folder: IShellItem =
        match unsafe { SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) } {
            Ok(value) => value,
            Err(_) => return Vec::new(),
        };
    let enumerator: IEnumShellItems =
        match unsafe { folder.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems) } {
            Ok(value) => value,
            Err(_) => return Vec::new(),
        };
    let mut entries: Vec<AppEntry> = Vec::new();
    loop {
        let mut item: [Option<IShellItem>; 1] = [None];
        let mut fetched = 0u32;
        let result = unsafe { enumerator.Next(&mut item, Some(&mut fetched as *mut u32)) };
        if result.is_err() || fetched == 0 {
            break;
        }
        let Some(shell_item) = item[0].take() else {
            continue;
        };
        let name = display_name(&shell_item, SIGDN_NORMALDISPLAY);
        let app_id = display_name(&shell_item, SIGDN_PARENTRELATIVEPARSING);
        if name.trim().is_empty() || app_id.trim().is_empty() {
            continue;
        }
        entries.push(AppEntry {
            name: name.trim().to_string(),
            app_id: app_id.trim().to_string(),
        });
    }
    entries
}

// 读取 Shell 项的显示名或解析名（AppsFolder 子项的解析名即 AppUserModelID）；失败返回空串。
fn display_name(item: &IShellItem, kind: SIGDN) -> String {
    match unsafe { item.GetDisplayName(kind) } {
        Ok(pointer) => take_pwstr(pointer),
        Err(_) => String::new(),
    }
}

// 只保留带 `!` 的商店应用 AppID，桌面应用已由快捷方式与卸载项覆盖。
fn uwp_launcher(entry: &AppEntry) -> Option<LauncherView> {
    let app_id = entry.app_id.trim();
    let name = entry.name.trim();
    if !app_id.contains('!') || name.is_empty() {
        return None;
    }
    Some(LauncherView {
        launcher_id: format!(
            "scan.{}",
            stable_hash(&format!("uwp:{}", normalize_target_key(app_id)))
        ),
        name: name.to_string(),
        icon: None,
        target: app_id.to_string(),
        args: String::new(),
        sources: vec![LauncherSource::StartMenu],
        kind: LauncherKind::Uwp,
        open_directory: false,
        open_files: Vec::new(),
        publisher: None,
        version: None,
        install_dir: None,
    })
}
