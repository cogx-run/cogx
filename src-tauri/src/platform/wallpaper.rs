//! 桌面壁纸层适配：Windows 把壁纸窗口嵌进桌面 WorkerW，macOS 降为桌面层级，其余平台靠置底窗口兜底。

use tauri::WebviewWindow;

/// 把壁纸窗口贴到指定显示器的桌面壁纸层；参数为显示器物理坐标与物理尺寸，返回实际采用的宿主说明。
pub fn attach_desktop_window(
    window: &WebviewWindow,
    monitor: (i32, i32, u32, u32),
) -> anyhow::Result<String> {
    #[cfg(target_os = "windows")]
    {
        attach_windows_desktop_window(window, monitor)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = monitor;
        attach_macos_desktop_window(window)?;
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

/// 壁纸窗口销毁后恢复普通窗口能力：Windows 解除父子关系前无需额外处理，这里仅保持接口可扩展。
pub fn detach_desktop_window(window: &WebviewWindow) {
    let _ = window.set_always_on_bottom(false);
}

// Windows：给 Progman 发送 0x052C 生成 WorkerW，把窗口挂到桌面壁纸层下并按物理像素铺满目标显示器。
#[cfg(target_os = "windows")]
fn attach_windows_desktop_window(
    window: &WebviewWindow,
    monitor: (i32, i32, u32, u32),
) -> anyhow::Result<String> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Foundation::WPARAM;
    use windows::Win32::Graphics::Gdi::MapWindowPoints;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    use windows::Win32::UI::WindowsAndMessaging::GW_HWNDPREV;
    use windows::Win32::UI::WindowsAndMessaging::GetWindow;
    use windows::Win32::UI::WindowsAndMessaging::HWND_TOP;
    use windows::Win32::UI::WindowsAndMessaging::SMTO_NORMAL;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOW;
    use windows::Win32::UI::WindowsAndMessaging::SWP_FRAMECHANGED;
    use windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE;
    use windows::Win32::UI::WindowsAndMessaging::SWP_SHOWWINDOW;
    use windows::Win32::UI::WindowsAndMessaging::SendMessageTimeoutW;
    use windows::Win32::UI::WindowsAndMessaging::SetParent;
    use windows::Win32::UI::WindowsAndMessaging::SetWindowPos;
    use windows::Win32::UI::WindowsAndMessaging::ShowWindow;
    use windows::core::PCWSTR;
    use windows::core::w;

    let hwnd = window.hwnd()?;
    let (x, y, width, height) = monitor;
    let progman = unsafe {
        FindWindowW(w!("Progman"), PCWSTR::null())
            .ok()
            .filter(|handle| !handle.0.is_null())
    };
    if let Some(progman) = progman {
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
    let target_center_x = x + (width as i32 / 2);
    let target_center_y = y + (height as i32 / 2);
    let candidates = unsafe { find_desktop_hosts(progman, target_center_x, target_center_y) };
    let mut errors: Vec<String> = Vec::new();
    for host_info in candidates {
        let host_name = unsafe { window_class_name(host_info.host) };
        let attached = unsafe { SetParent(hwnd, Some(host_info.host)) };
        match attached {
            Ok(_) => {
                unsafe {
                    apply_desktop_ex_styles(hwnd);
                    // 保持窗口原样式只改父子关系；坐标换算到宿主客户区，避免多屏与 DPI 缩放偏移。
                    let mut point = POINT { x, y };
                    let _ = MapWindowPoints(
                        None,
                        Some(host_info.host),
                        std::slice::from_mut(&mut point),
                    );
                    let insert_after = host_info.below.or(Some(HWND_TOP));
                    let _ = SetWindowPos(
                        hwnd,
                        insert_after,
                        point.x,
                        point.y,
                        width as i32,
                        height as i32,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
                    );
                    let _ = ShowWindow(hwnd, SW_SHOW);
                }
                return Ok(format!("host={host_name}"));
            }
            Err(error) => {
                errors.push(format!("{host_name}:{error}"));
            }
        }
    }
    // 所有桌面宿主都嵌入失败时，把窗口放到桌面之上、其它应用之下，至少保证可见且铺满目标显示器。
    let fallback_anchor =
        unsafe { progman.and_then(|progman| GetWindow(progman, GW_HWNDPREV).ok()) };
    unsafe {
        apply_desktop_ex_styles(hwnd);
        let insert_after = fallback_anchor.or(Some(HWND_TOP));
        let _ = SetWindowPos(
            hwnd,
            insert_after,
            x,
            y,
            width as i32,
            height as i32,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        );
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    Ok(format!(
        "fallback-top-level set_parent_errors=[{}]",
        errors.join(",")
    ))
}

// 桌面宿主定位结果：宿主窗口与需要插入其下方的图标层窗口。
#[cfg(target_os = "windows")]
#[derive(Clone, Copy)]
struct DesktopHost {
    host: windows::Win32::Foundation::HWND,
    below: Option<windows::Win32::Foundation::HWND>,
}

// 枚举过程中的中间状态。
#[cfg(target_os = "windows")]
struct HostSearch {
    defview_host: Option<windows::Win32::Foundation::HWND>,
    defview: Option<windows::Win32::Foundation::HWND>,
    sibling_worker: Option<windows::Win32::Foundation::HWND>,
}

// 查找桌面宿主候选（按优先级）：Win11 24H2 的 Progman 内嵌 WorkerW、经典顶层壁纸 WorkerW、图标宿主 DefView 下方。
#[cfg(target_os = "windows")]
unsafe fn find_desktop_hosts(
    progman: Option<windows::Win32::Foundation::HWND>,
    target_x: i32,
    target_y: i32,
) -> Vec<DesktopHost> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::WindowsAndMessaging::EnumWindows;

    let mut search = HostSearch {
        defview_host: None,
        defview: None,
        sibling_worker: None,
    };
    let search_pointer: *mut HostSearch = &mut search;
    unsafe {
        let _ = EnumWindows(Some(enum_host_window), LPARAM(search_pointer as isize));
    }
    let mut raw: Vec<DesktopHost> = Vec::new();
    if let Some(progman) = progman
        && let Some(worker) = unsafe { find_progman_child_worker(progman, target_x, target_y) }
    {
        raw.push(DesktopHost {
            host: worker,
            below: None,
        });
    }
    if let Some(worker) = search.sibling_worker {
        raw.push(DesktopHost {
            host: worker,
            below: None,
        });
    }
    if let Some(worker) = unsafe { find_worker_without_defview(target_x, target_y) } {
        raw.push(DesktopHost {
            host: worker,
            below: None,
        });
    }
    if let Some(host) = search.defview_host {
        raw.push(DesktopHost {
            host,
            below: search.defview,
        });
    }
    if let Some(progman) = progman {
        let defview = unsafe { find_defview_descendant(progman) };
        raw.push(DesktopHost {
            host: progman,
            below: defview,
        });
    }
    let mut covering: Vec<DesktopHost> = Vec::new();
    let mut visible: Vec<DesktopHost> = Vec::new();
    for candidate in raw {
        if !unsafe { host_is_usable(candidate.host) } {
            continue;
        }
        if unsafe { host_covers_point(candidate.host, target_x, target_y) } {
            covering.push(candidate);
        } else {
            visible.push(candidate);
        }
    }
    covering.extend(visible);
    covering
}

// 查找 Progman 的子 WorkerW（Windows 11 24H2 桌面壁纸层位于 Progman 内部）。
#[cfg(target_os = "windows")]
unsafe fn find_progman_child_worker(
    progman: windows::Win32::Foundation::HWND,
    target_x: i32,
    target_y: i32,
) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    use windows::core::PCWSTR;
    use windows::core::w;

    unsafe {
        let mut current = FindWindowExW(Some(progman), None, w!("WorkerW"), PCWSTR::null()).ok();
        let mut visible_fallback = None;
        while let Some(worker) = current {
            if host_is_usable(worker) {
                if host_covers_point(worker, target_x, target_y) {
                    return Some(worker);
                }
                if visible_fallback.is_none() {
                    visible_fallback = Some(worker);
                }
            }
            current =
                FindWindowExW(Some(progman), Some(worker), w!("WorkerW"), PCWSTR::null()).ok();
        }
        visible_fallback
    }
}

// 宿主是否可见，过滤系统里的不可见占位 WorkerW（常见 136x38 幽灵窗口）。
#[cfg(target_os = "windows")]
unsafe fn host_is_usable(hwnd: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;

    unsafe { IsWindowVisible(hwnd).as_bool() }
}

// 判断窗口矩形是否覆盖指定屏幕坐标点，防止把窗口嵌进不覆盖目标显示器的隐藏 WorkerW。
#[cfg(target_os = "windows")]
unsafe fn host_covers_point(hwnd: windows::Win32::Foundation::HWND, x: i32, y: i32) -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

    let mut rect = RECT::default();
    let ok = unsafe { GetWindowRect(hwnd, &mut rect).is_ok() };
    ok && x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

// EnumWindows 回调：只检查 Progman / WorkerW 顶层窗口，找到含 SHELLDLL_DefView 的宿主并尝试取其后继 WorkerW。
#[cfg(target_os = "windows")]
unsafe extern "system" fn enum_host_window(
    top: windows::Win32::Foundation::HWND,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::core::BOOL {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    use windows::core::PCWSTR;
    use windows::core::w;

    unsafe {
        let state = &mut *(lparam.0 as *mut HostSearch);
        let class_name = window_class_name(top);
        if !class_name.eq_ignore_ascii_case("Progman")
            && !class_name.eq_ignore_ascii_case("WorkerW")
        {
            return windows::core::BOOL(1);
        }
        let Some(defview) = find_defview_descendant(top) else {
            return windows::core::BOOL(1);
        };
        state.defview_host = Some(top);
        state.defview = Some(defview);
        state.sibling_worker = FindWindowExW(None, Some(top), w!("WorkerW"), PCWSTR::null()).ok();
        windows::core::BOOL(0)
    }
}

// 读取窗口类名；失败返回空串。
#[cfg(target_os = "windows")]
unsafe fn window_class_name(hwnd: windows::Win32::Foundation::HWND) -> String {
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;

    let mut buffer = [0u16; 64];
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) };
    if length <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..length as usize])
}

// 查找指定宿主下的 SHELLDLL_DefView（桌面图标层）：先查直接子窗口，再用 EnumChildWindows 递归兜底。
#[cfg(target_os = "windows")]
unsafe fn find_defview_descendant(
    parent: windows::Win32::Foundation::HWND,
) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::WindowsAndMessaging::EnumChildWindows;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    use windows::core::PCWSTR;
    use windows::core::w;

    struct ChildSearch {
        found: Option<HWND>,
    }

    unsafe extern "system" fn child_callback(child: HWND, lparam: LPARAM) -> windows::core::BOOL {
        unsafe {
            let state = &mut *(lparam.0 as *mut ChildSearch);
            if window_class_name(child).eq_ignore_ascii_case("SHELLDLL_DefView") {
                state.found = Some(child);
                return windows::core::BOOL(0);
            }
            windows::core::BOOL(1)
        }
    }

    let direct =
        unsafe { FindWindowExW(Some(parent), None, w!("SHELLDLL_DefView"), PCWSTR::null()).ok() };
    if direct.is_some() {
        return direct;
    }
    let mut search = ChildSearch { found: None };
    let pointer: *mut ChildSearch = &mut search;
    unsafe {
        let _ = EnumChildWindows(Some(parent), Some(child_callback), LPARAM(pointer as isize));
    }
    search.found
}

// 查找不含 DefView 的顶层 WorkerW（桌面壁纸层）：优先覆盖目标显示器中心点的那个。
#[cfg(target_os = "windows")]
unsafe fn find_worker_without_defview(
    target_x: i32,
    target_y: i32,
) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    use windows::core::PCWSTR;
    use windows::core::w;

    let mut fallback = None;
    unsafe {
        let mut current = FindWindowExW(None, None, w!("WorkerW"), PCWSTR::null()).ok();
        while let Some(worker) = current {
            if host_is_usable(worker) && find_defview_descendant(worker).is_none() {
                if host_covers_point(worker, target_x, target_y) {
                    return Some(worker);
                }
                if fallback.is_none() {
                    fallback = Some(worker);
                }
            }
            current = FindWindowExW(None, Some(worker), w!("WorkerW"), PCWSTR::null()).ok();
        }
    }
    fallback
}

// 只扩展窗口样式：不抢焦点、不占任务栏、鼠标穿透；保持原窗口样式避免破坏 WebView2/Tauri 可见性。
#[cfg(target_os = "windows")]
unsafe fn apply_desktop_ex_styles(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::UI::WindowsAndMessaging::GWL_EXSTYLE;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW;
    use windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW;
    use windows::Win32::UI::WindowsAndMessaging::WS_EX_NOACTIVATE;
    use windows::Win32::UI::WindowsAndMessaging::WS_EX_TOOLWINDOW;
    use windows::Win32::UI::WindowsAndMessaging::WS_EX_TRANSPARENT;

    unsafe {
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next_ex_style = ex_style
            | (WS_EX_NOACTIVATE.0 as isize)
            | (WS_EX_TOOLWINDOW.0 as isize)
            | (WS_EX_TRANSPARENT.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex_style);
    }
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
