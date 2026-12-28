//! 桌面壁纸层适配：Windows 把壁纸窗口嵌进桌面 WorkerW，macOS 降为桌面层级，其余平台靠置底窗口兜底。

use tauri::WebviewWindow;

/// 把壁纸窗口贴到指定显示器的桌面壁纸层；参数为显示器物理坐标与物理尺寸。
pub fn attach_desktop_window(
    window: &WebviewWindow,
    monitor: (i32, i32, u32, u32),
) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        attach_windows_desktop_window(window, monitor)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = monitor;
        attach_macos_desktop_window(window)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = monitor;
        window
            .set_always_on_bottom(true)
            .map_err(|error| anyhow::anyhow!("failed to set wallpaper window bottom: {error}"))?;
        Ok(())
    }
}

/// 壁纸窗口销毁后恢复普通窗口能力：Windows 解除父子关系前无需额外处理，这里仅保持接口可扩展。
pub fn detach_desktop_window(window: &WebviewWindow) {
    let _ = window.set_always_on_bottom(false);
}

// Windows：给 Progman 发送 0x052C 生成 WorkerW，把窗口挂到桌面壁纸 WorkerW 下并按显示器坐标铺满。
#[cfg(target_os = "windows")]
fn attach_windows_desktop_window(
    window: &WebviewWindow,
    monitor: (i32, i32, u32, u32),
) -> anyhow::Result<()> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::Foundation::WPARAM;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    use windows::Win32::UI::WindowsAndMessaging::GWL_EXSTYLE;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    use windows::Win32::UI::WindowsAndMessaging::HWND_BOTTOM;
    use windows::Win32::UI::WindowsAndMessaging::HWND_TOP;
    use windows::Win32::UI::WindowsAndMessaging::SMTO_NORMAL;
    use windows::Win32::UI::WindowsAndMessaging::SWP_FRAMECHANGED;
    use windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE;
    use windows::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW;
    use windows::Win32::UI::WindowsAndMessaging::SendMessageTimeoutW;
    use windows::Win32::UI::WindowsAndMessaging::SetParent;
    use windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW;
    use windows::Win32::UI::WindowsAndMessaging::SetWindowPos;
    use windows::Win32::UI::WindowsAndMessaging::WS_EX_NOACTIVATE;
    use windows::Win32::UI::WindowsAndMessaging::WS_EX_TOOLWINDOW;
    use windows::core::PCWSTR;
    use windows::core::w;

    let hwnd = window.hwnd()?;
    let (x, y, width, height) = monitor;
    let _ = window.set_always_on_bottom(true);
    let progman = unsafe { FindWindowW(w!("Progman"), PCWSTR::null()) };
    if let Ok(progman) = progman {
        unsafe {
            let _ = SendMessageTimeoutW(
                progman,
                0x052C,
                WPARAM(0),
                LPARAM(0),
                SMTO_NORMAL,
                1000,
                None,
            );
        }
    }
    let worker = unsafe { find_wallpaper_worker() };
    if let Some(worker) = worker {
        unsafe {
            let _ = SetParent(hwnd, Some(worker));
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let next_style = style | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize);
            let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_style);
            let mut parent_rect = std::mem::zeroed();
            if GetWindowRect(worker, &mut parent_rect).is_ok() {
                let offset_x = x - parent_rect.left;
                let offset_y = y - parent_rect.top;
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOP),
                    offset_x,
                    offset_y,
                    width as i32,
                    height as i32,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
                );
                return Ok(());
            }
        }
    }
    // 找不到 WorkerW 时退回普通置底窗口，至少不遮挡其他应用且铺满目标显示器。
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_BOTTOM),
            x,
            y,
            width as i32,
            height as i32,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
    Ok(())
}

// 查找桌面壁纸层的 WorkerW：优先取 SHELLDLL_DefView 所在窗口之后的同级 WorkerW，其次取无 DefView 的 WorkerW。
#[cfg(target_os = "windows")]
unsafe fn find_wallpaper_worker() -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::WindowsAndMessaging::EnumWindows;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    use windows::core::BOOL;
    use windows::core::PCWSTR;
    use windows::core::w;

    struct Search {
        worker: Option<HWND>,
    }

    unsafe extern "system" fn callback(top: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let state = &mut *(lparam.0 as *mut Search);
            let has_defview =
                FindWindowExW(Some(top), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok();
            if has_defview
                && let Ok(worker) = FindWindowExW(None, Some(top), w!("WorkerW"), PCWSTR::null())
            {
                state.worker = Some(worker);
                return BOOL(0);
            }
            BOOL(1)
        }
    }

    let mut search = Search { worker: None };
    let search_pointer: *mut Search = &mut search;
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(search_pointer as isize));
    }
    if search.worker.is_some() {
        return search.worker;
    }
    unsafe {
        let mut current = FindWindowExW(None, None, w!("WorkerW"), PCWSTR::null()).ok();
        while let Some(worker) = current {
            let has_defview =
                FindWindowExW(Some(worker), None, w!("SHELLDLL_DefView"), PCWSTR::null()).is_ok();
            if !has_defview {
                return Some(worker);
            }
            current = FindWindowExW(None, Some(worker), w!("WorkerW"), PCWSTR::null()).ok();
        }
    }
    None
}

// macOS：把窗口降到桌面图标之下、系统壁纸之上的层级，并忽略鼠标事件。
#[cfg(target_os = "macos")]
fn attach_macos_desktop_window(window: &WebviewWindow) -> anyhow::Result<()> {
    use objc2_app_kit::NSWindow;

    let _ = window.set_always_on_bottom(true);
    let pointer = window.ns_window()? as *mut NSWindow;
    if pointer.is_null() {
        return Ok(());
    }
    let ns_window = unsafe { &*pointer };
    // kCGDesktopIconWindowLevel (-2147483603) 下一级：位于桌面图标下方、系统壁纸上方。
    ns_window.setLevel(-2_147_483_604);
    ns_window.setIgnoresMouseEvents(true);
    Ok(())
}
