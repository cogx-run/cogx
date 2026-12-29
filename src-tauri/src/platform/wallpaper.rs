//! 桌面壁纸层适配：把壁纸窗口放到指定显示器的桌面层并精确铺满，返回采用的宿主诊断信息。

use tauri::WebviewWindow;

/// 把壁纸窗口贴到指定显示器的桌面壁纸层；参数为显示器物理坐标与物理尺寸。
pub fn attach_desktop_window(
    window: &WebviewWindow,
    monitor: (i32, i32, u32, u32),
) -> anyhow::Result<String> {
    #[cfg(target_os = "windows")]
    {
        windows_desktop::attach(window, monitor)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = monitor;
        macos_desktop::attach(window)?;
        Ok("macos-desktop-level".to_string())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = monitor;
        window
            .set_always_on_bottom(true)
            .map_err(|error| anyhow::anyhow!("failed to set wallpaper window bottom: {error}"))?;
        Ok("bottom-fallback".to_string())
    }
}

// macOS：把窗口降到桌面图标之下、系统壁纸之上的层级，跨所有桌面空间常驻并忽略鼠标事件。
#[cfg(target_os = "macos")]
mod macos_desktop {
    use objc2_app_kit::NSWindow;
    use objc2_app_kit::NSWindowCollectionBehavior;
    use tauri::WebviewWindow;

    // 设置桌面层级、跨空间行为并禁用鼠标事件。
    pub(super) fn attach(window: &WebviewWindow) -> anyhow::Result<()> {
        let _ = window.set_always_on_bottom(true);
        let pointer = window.ns_window()? as *mut NSWindow;
        if pointer.is_null() {
            return Ok(());
        }
        let ns_window = unsafe { &*pointer };
        // kCGDesktopIconWindowLevel (-2147483603) 下一级：位于桌面图标下方、系统壁纸上方。
        ns_window.setLevel(-2_147_483_604);
        ns_window.setIgnoresMouseEvents(true);
        // 跟随切到任意桌面空间并保持固定，同时不进入窗口切换循环。
        ns_window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::Stationary
                | NSWindowCollectionBehavior::IgnoresCycle,
        );
        Ok(())
    }
}

// Windows 桌面壁纸层：查找可用的桌面宿主，尝试挂入并铺满目标显示器。
#[cfg(target_os = "windows")]
mod windows_desktop {
    use tauri::WebviewWindow;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Foundation::WPARAM;
    use windows::Win32::Graphics::Gdi::MapWindowPoints;
    use windows::Win32::UI::WindowsAndMessaging::EnumChildWindows;
    use windows::Win32::UI::WindowsAndMessaging::EnumWindows;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    use windows::Win32::UI::WindowsAndMessaging::GW_HWNDPREV;
    use windows::Win32::UI::WindowsAndMessaging::GWL_EXSTYLE;
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
    use windows::Win32::UI::WindowsAndMessaging::GetWindow;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    use windows::Win32::UI::WindowsAndMessaging::HWND_TOP;
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    use windows::Win32::UI::WindowsAndMessaging::SMTO_NORMAL;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;
    use windows::Win32::UI::WindowsAndMessaging::SWP_FRAMECHANGED;
    use windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE;
    use windows::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW;
    use windows::Win32::UI::WindowsAndMessaging::SendMessageTimeoutW;
    use windows::Win32::UI::WindowsAndMessaging::SetParent;
    use windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW;
    use windows::Win32::UI::WindowsAndMessaging::SetWindowPos;
    use windows::Win32::UI::WindowsAndMessaging::ShowWindow;
    use windows::Win32::UI::WindowsAndMessaging::WS_EX_NOACTIVATE;
    use windows::Win32::UI::WindowsAndMessaging::WS_EX_TOOLWINDOW;
    use windows::Win32::UI::WindowsAndMessaging::WS_EX_TRANSPARENT;
    use windows::core::BOOL;
    use windows::core::PCWSTR;
    use windows::core::w;

    // 桌面宿主候选：宿主窗口与需要插到其下方的图标层（避免盖住桌面图标）。
    #[derive(Clone, Copy)]
    struct HostCandidate {
        host: HWND,
        insert_below: Option<HWND>,
    }

    // 桌面结构探测结果。
    struct DesktopSnapshot {
        progman: Option<HWND>,
        defview_host: Option<HWND>,
        defview: Option<HWND>,
        sibling_worker: Option<HWND>,
    }

    // 把壁纸窗口嵌入桌面宿主并铺满目标显示器物理矩形。
    pub(super) fn attach(
        window: &WebviewWindow,
        monitor: (i32, i32, u32, u32),
    ) -> anyhow::Result<String> {
        let hwnd = window.hwnd()?;
        let (x, y, width, height) = monitor;
        let progman = unsafe { find_progman() };
        if let Some(progman) = progman {
            unsafe {
                let result = std::ptr::null_mut();
                let _ = SendMessageTimeoutW(
                    progman,
                    0x052C,
                    WPARAM(0),
                    LPARAM(0),
                    SMTO_NORMAL,
                    1000,
                    Some(result),
                );
            }
        }
        let snapshot = unsafe { take_snapshot(progman) };
        let candidates =
            unsafe { build_candidates(&snapshot, x + width as i32 / 2, y + height as i32 / 2) };
        let mut errors: Vec<String> = Vec::new();
        for candidate in &candidates {
            let class_name = unsafe { class_name(candidate.host) };
            match unsafe { SetParent(hwnd, Some(candidate.host)) } {
                Ok(_) => {
                    unsafe {
                        apply_desktop_window_style(hwnd);
                        position_in_host(hwnd, candidate, (x, y, width, height));
                        let _ = ShowWindow(hwnd, SW_SHOW);
                    }
                    return Ok(format!("host={class_name} {}", unsafe {
                        window_diagnostics(hwnd)
                    }));
                }
                Err(error) => {
                    errors.push(format!("{class_name}:{error}"));
                }
            }
        }
        // 所有宿主都失败时，把壁纸放在桌面正上方、其它应用下方，保证可见。
        let anchor = unsafe { progman.and_then(|progman| GetWindow(progman, GW_HWNDPREV).ok()) };
        unsafe {
            apply_desktop_window_style(hwnd);
            let _ = SetWindowPos(
                hwnd,
                anchor.or(Some(HWND_TOP)),
                x,
                y,
                width as i32,
                height as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
            );
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        Ok(format!(
            "fallback-top-level set_parent_errors=[{}] {}",
            errors.join(","),
            unsafe { window_diagnostics(hwnd) }
        ))
    }

    // 查找 Progman 顶层窗口。
    unsafe fn find_progman() -> Option<HWND> {
        unsafe {
            FindWindowW(w!("Progman"), PCWSTR::null())
                .ok()
                .filter(|handle| !handle.0.is_null())
        }
    }

    // 采集当前桌面结构：Progman、图标宿主 DefView 以及经典顶层壁纸 WorkerW。
    unsafe fn take_snapshot(progman: Option<HWND>) -> DesktopSnapshot {
        struct Search {
            defview_host: Option<HWND>,
            defview: Option<HWND>,
            sibling_worker: Option<HWND>,
        }

        unsafe extern "system" fn callback(top: HWND, lparam: LPARAM) -> BOOL {
            unsafe {
                let state = &mut *(lparam.0 as *mut Search);
                let class = class_name(top);
                if !class.eq_ignore_ascii_case("Progman") && !class.eq_ignore_ascii_case("WorkerW")
                {
                    return BOOL(1);
                }
                let Some(defview) = find_defview(top) else {
                    return BOOL(1);
                };
                state.defview_host = Some(top);
                state.defview = Some(defview);
                state.sibling_worker =
                    FindWindowExW(None, Some(top), w!("WorkerW"), PCWSTR::null()).ok();
                BOOL(0)
            }
        }

        let mut search = Search {
            defview_host: None,
            defview: None,
            sibling_worker: None,
        };
        let pointer: *mut Search = &mut search;
        unsafe {
            let _ = EnumWindows(Some(callback), LPARAM(pointer as isize));
        }
        DesktopSnapshot {
            progman,
            defview_host: search.defview_host,
            defview: search.defview,
            sibling_worker: search.sibling_worker,
        }
    }

    // 按优先级收集可用宿主：Win11 24H2 内嵌 WorkerW → 经典 WorkerW → 图标宿主 DefView 下方 → Progman。
    unsafe fn build_candidates(
        snapshot: &DesktopSnapshot,
        target_x: i32,
        target_y: i32,
    ) -> Vec<HostCandidate> {
        let mut raw: Vec<HostCandidate> = Vec::new();
        if let Some(progman) = snapshot.progman {
            let mut child =
                unsafe { FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null()).ok() };
            while let Some(worker) = child {
                if unsafe { is_visible(worker) } {
                    raw.push(HostCandidate {
                        host: worker,
                        insert_below: None,
                    });
                }
                child = unsafe {
                    FindWindowExW(Some(progman), Some(worker), w!("WorkerW"), PCWSTR::null()).ok()
                };
            }
        }
        if let Some(worker) = snapshot.sibling_worker {
            raw.push(HostCandidate {
                host: worker,
                insert_below: None,
            });
        }
        if let Some(worker) = unsafe { find_visible_worker_without_defview() } {
            raw.push(HostCandidate {
                host: worker,
                insert_below: None,
            });
        }
        if let Some(host) = snapshot.defview_host {
            raw.push(HostCandidate {
                host,
                insert_below: snapshot.defview,
            });
        }
        if let Some(progman) = snapshot.progman {
            raw.push(HostCandidate {
                host: progman,
                insert_below: snapshot.defview,
            });
        }
        let mut covering: Vec<HostCandidate> = Vec::new();
        let mut others: Vec<HostCandidate> = Vec::new();
        for candidate in raw {
            if !unsafe { is_visible(candidate.host) } {
                continue;
            }
            if unsafe { covers_point(candidate.host, target_x, target_y) } {
                covering.push(candidate);
            } else {
                others.push(candidate);
            }
        }
        covering.extend(others);
        covering
    }

    // 查找顶层可见且没有 DefView 子窗口的 WorkerW。
    unsafe fn find_visible_worker_without_defview() -> Option<HWND> {
        unsafe {
            let mut current = FindWindowExW(None, None, w!("WorkerW"), PCWSTR::null()).ok();
            while let Some(worker) = current {
                if is_visible(worker) && find_defview(worker).is_none() {
                    return Some(worker);
                }
                current = FindWindowExW(None, Some(worker), w!("WorkerW"), PCWSTR::null()).ok();
            }
        }
        None
    }

    // 查找宿主下的 SHELLDLL_DefView（桌面图标层）。
    unsafe fn find_defview(parent: HWND) -> Option<HWND> {
        let direct = unsafe {
            FindWindowExW(Some(parent), None, w!("SHELLDLL_DefView"), PCWSTR::null()).ok()
        };
        if direct.is_some() {
            return direct;
        }
        struct ChildSearch {
            found: Option<HWND>,
        }
        unsafe extern "system" fn callback(child: HWND, lparam: LPARAM) -> BOOL {
            unsafe {
                let state = &mut *(lparam.0 as *mut ChildSearch);
                if class_name(child).eq_ignore_ascii_case("SHELLDLL_DefView") {
                    state.found = Some(child);
                    return BOOL(0);
                }
                BOOL(1)
            }
        }
        let mut search = ChildSearch { found: None };
        let pointer: *mut ChildSearch = &mut search;
        unsafe {
            let _ = EnumChildWindows(Some(parent), Some(callback), LPARAM(pointer as isize));
        }
        search.found
    }

    // 读取窗口类名。
    unsafe fn class_name(hwnd: HWND) -> String {
        let mut buffer = [0u16; 64];
        let length = unsafe { GetClassNameW(hwnd, &mut buffer) };
        if length <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buffer[..length as usize])
    }

    // 窗口是否可见。
    unsafe fn is_visible(hwnd: HWND) -> bool {
        unsafe { IsWindowVisible(hwnd).as_bool() }
    }

    // 窗口矩形是否覆盖指定屏幕坐标点。
    unsafe fn covers_point(hwnd: HWND, x: i32, y: i32) -> bool {
        let mut rect = RECT::default();
        let ok = unsafe { GetWindowRect(hwnd, &mut rect).is_ok() };
        ok && x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
    }

    // 只追加不抢焦点、不占任务栏、鼠标穿透扩展样式，保持窗口自身样式不变。
    unsafe fn apply_desktop_window_style(hwnd: HWND) {
        unsafe {
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let next = ex_style
                | (WS_EX_NOACTIVATE.0 as isize)
                | (WS_EX_TOOLWINDOW.0 as isize)
                | (WS_EX_TRANSPARENT.0 as isize);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
    }

    // 在宿主客户区内定位子窗口，并确保目标显示器物理矩形完整铺满。
    unsafe fn position_in_host(
        hwnd: HWND,
        candidate: &HostCandidate,
        monitor: (i32, i32, u32, u32),
    ) {
        let (x, y, width, height) = monitor;
        unsafe {
            let mut point = POINT { x, y };
            let _ = MapWindowPoints(None, Some(candidate.host), std::slice::from_mut(&mut point));
            let insert_after = candidate.insert_below.or(Some(HWND_TOP));
            let _ = SetWindowPos(
                hwnd,
                insert_after,
                point.x,
                point.y,
                width as i32,
                height as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
            );
        }
    }

    // 采集壁纸窗口当前可见性、矩形与父窗口类名，写入系统日志用于排查。
    unsafe fn window_diagnostics(hwnd: HWND) -> String {
        unsafe {
            let mut rect = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rect);
            let visible = IsWindowVisible(hwnd).as_bool();
            let parent =
                windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd).unwrap_or_default();
            let parent_class = if parent.0.is_null() {
                "none".to_string()
            } else {
                class_name(parent)
            };
            format!(
                "visible={visible} rect={},{},{},{} parent={parent_class}",
                rect.left, rect.top, rect.right, rect.bottom
            )
        }
    }
}
