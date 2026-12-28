//! 窗口外观平台差异：宿主窗口 macOS 保留原生红绿灯/边框/阴影（Overlay），其他平台自绘标题栏与圆角边框；
//! dialog 窗口全平台自绘标题栏且不透明；Solo/Weblet 与独立 Dock 窗口按生效的 titlebar 与 transparent 生成外观。
//! 宿主窗口与弹窗不启用透明窗口；Windows 优先使用 DWM 圆角，不支持时回退窗口区域裁剪。
//! 独立 Dock 窗口全平台透明绘制并在 Windows 叠加原生 Acrylic；任意 Solo 插件（含 Weblet）都可启用透明窗口与 `no_redirection_bitmap`。

use tauri::WebviewWindow;
use tauri::window::Color;

/// 宿主窗口圆角半径（逻辑像素），与 macOS 原生窗口观感一致。
pub const HOST_WINDOW_RADIUS: f64 = 10.0;

/// 平台窗口外观参数：由窗口层读取后应用到 WebviewWindowBuilder。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowChrome {
    /// 是否保留系统原生边框与标题栏。
    pub decorations: bool,
    /// 是否启用无边框窗口阴影；None 表示使用 Tauri 默认值。
    pub shadow: Option<bool>,
    /// 是否启用透明窗口绘制。
    pub transparent: bool,
    /// Webview 背景色：宿主与不透明插件为白色，透明插件为全透明。
    pub background: Color,
    /// macOS 是否使用 Overlay 标题栏保留原生红绿灯。
    pub overlay_titlebar: bool,
}

/// 宿主窗口外观：全平台不透明背景，macOS 用 Overlay 保留原生红绿灯/边框/阴影；Windows/Linux 自绘标题栏与圆角边框。
pub fn host_window_chrome() -> WindowChrome {
    #[cfg(target_os = "macos")]
    {
        WindowChrome {
            decorations: true,
            shadow: None,
            transparent: false,
            background: Color(255, 255, 255, 255),
            overlay_titlebar: true,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        WindowChrome {
            decorations: false,
            shadow: Some(false),
            transparent: false,
            background: Color(255, 255, 255, 255),
            overlay_titlebar: false,
        }
    }
}

/// dialog 窗口外观：宿主弹窗全平台统一不透明窗口，Windows 用窗口区域裁剪圆角。
pub fn dialog_window_chrome() -> WindowChrome {
    let shadow = if cfg!(target_os = "windows") {
        Some(false)
    } else {
        None
    };
    WindowChrome {
        decorations: false,
        shadow,
        transparent: false,
        background: Color(255, 255, 255, 255),
        overlay_titlebar: false,
    }
}

/// 独立 Dock 窗口外观：始终以透明窗口能力创建，便于运行中切换透明背景；
/// titlebar 控制系统标题栏与边框；初始背景色由 transparent 决定。
pub fn dock_window_chrome(titlebar: bool, transparent: bool) -> WindowChrome {
    let background = if transparent {
        Color(0, 0, 0, 0)
    } else {
        Color(255, 255, 255, 255)
    };
    let shadow = if titlebar {
        None
    } else if cfg!(target_os = "windows") {
        Some(false)
    } else {
        None
    };
    WindowChrome {
        decorations: titlebar,
        shadow,
        transparent: true,
        background,
        overlay_titlebar: false,
    }
}

/// 独立 Dock 窗口系统毛玻璃：Windows 使用原生 Acrylic；其它平台由页面 CSS 自绘。
pub fn apply_dock_backdrop(window: &WebviewWindow, transparent: bool) -> anyhow::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use tauri::window::Effect;
        use tauri::window::EffectsBuilder;
        if transparent {
            window
                .set_effects(EffectsBuilder::new().effect(Effect::Acrylic).build())
                .map_err(|error| anyhow::anyhow!("failed to apply acrylic effect: {error}"))?;
        } else {
            window
                .set_effects(None::<tauri::utils::config::WindowEffectsConfig>)
                .map_err(|error| anyhow::anyhow!("failed to clear window effects: {error}"))?;
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, transparent);
        Ok(())
    }
}

/// Solo/Weblet 窗口外观：titlebar 控制原生标题栏与边框显示，transparent 控制窗口是否具备透明绘制能力。
///
/// 任意 Solo 插件（含 Weblet）都传入 `transparent = true` 以保留运行中切换透明背景的能力；
/// 实际 Webview 背景色由窗口层按当前生效的 `transparent` 状态设置；Weblet 的 titlebar 固定为 `true`。
pub fn plugin_window_chrome(titlebar: bool, transparent: bool) -> WindowChrome {
    let background = if transparent {
        Color(0, 0, 0, 0)
    } else {
        Color(255, 255, 255, 255)
    };
    let shadow = if titlebar {
        None
    } else if cfg!(target_os = "windows") {
        Some(false)
    } else {
        None
    };
    WindowChrome {
        decorations: titlebar,
        shadow,
        transparent,
        background,
        overlay_titlebar: false,
    }
}

/// 应用宿主窗口圆角：Windows 优先用 DWM 圆角，不支持时回退窗口区域裁剪（不依赖透明窗口）；其他平台交给系统原生圆角。
pub fn apply_host_window_corners(window: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        if let Err(error) = apply_windows_round_region(window) {
            eprintln!("[cogx] apply window rounded region failed: {error}");
        }
        let window_for_event = window.clone();
        window.on_window_event(move |event| {
            if !matches!(
                event,
                tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. }
            ) {
                return;
            }
            if let Err(error) = apply_windows_round_region(&window_for_event) {
                eprintln!("[cogx] update window rounded region failed: {error}");
            }
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window;
    }
}

// 读取 Windows 实际构建号：`GetVersionExW` 会受应用清单影响，改用 `RtlGetVersion` 拿真实版本。
#[cfg(target_os = "windows")]
fn windows_build_number() -> Option<u32> {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    let status = unsafe { RtlGetVersion(&mut info) };
    if status.0 < 0 {
        return None;
    }
    Some(info.dwBuildNumber)
}

// Windows 宿主窗口圆角：Win11 使用 DWM 系统圆角（不裁剪窗口区域，四角可斜向缩放）；
// Win10 明确走窗口区域裁剪，不依赖 DWM 对未知属性的返回值，避免圆角失效露出白角。
#[cfg(target_os = "windows")]
fn apply_windows_round_region(window: &WebviewWindow) -> anyhow::Result<()> {
    use windows::Win32::Graphics::Dwm::DWMWA_WINDOW_CORNER_PREFERENCE;
    use windows::Win32::Graphics::Dwm::DWMWCP_ROUND;
    use windows::Win32::Graphics::Dwm::DwmSetWindowAttribute;

    if let Some(build) = windows_build_number()
        && build < 22000
    {
        return apply_windows_round_region_fallback(window);
    }
    let hwnd = window.hwnd()?;
    let preference: windows::Win32::Graphics::Dwm::DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    let dwm_result = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&preference as *const windows::Win32::Graphics::Dwm::DWM_WINDOW_CORNER_PREFERENCE)
                .cast(),
            std::mem::size_of_val(&preference) as u32,
        )
    };
    if dwm_result.is_ok() {
        return Ok(());
    }
    apply_windows_round_region_fallback(window)
}

// Windows 10 回退方案：按窗口尺寸与 DPI 创建圆角矩形区域并应用到窗口；最大化时取消区域保持满屏方角。
#[cfg(target_os = "windows")]
fn apply_windows_round_region_fallback(window: &WebviewWindow) -> anyhow::Result<()> {
    use windows::Win32::Graphics::Gdi::CreateRoundRectRgn;
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::Graphics::Gdi::HGDIOBJ;
    use windows::Win32::Graphics::Gdi::SetWindowRgn;

    let hwnd = window.hwnd()?;
    if window.is_maximized()? {
        let _ = unsafe { SetWindowRgn(hwnd, None, true) };
        return Ok(());
    }
    let size = window.inner_size()?;
    if size.width == 0 || size.height == 0 {
        return Ok(());
    }
    let width = i32::try_from(size.width).unwrap_or(i32::MAX);
    let height = i32::try_from(size.height).unwrap_or(i32::MAX);
    let scale = window.scale_factor()?;
    let radius = ((HOST_WINDOW_RADIUS * scale).round() as i32).max(1);
    let region = unsafe { CreateRoundRectRgn(0, 0, width + 1, height + 1, radius * 2, radius * 2) };
    if region.is_invalid() {
        anyhow::bail!("failed to create rounded window region");
    }
    let result = unsafe { SetWindowRgn(hwnd, Some(region), true) };
    if result == 0 {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(region.0));
        }
        anyhow::bail!("failed to set rounded window region");
    }
    Ok(())
}

/// 当前运行平台标识：`macos` / `windows` / `linux` / `other`，供宿主标题栏选择布局。
pub fn current_platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "other"
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::dialog_window_chrome;
    use super::dock_window_chrome;
    use super::host_window_chrome;
    use super::plugin_window_chrome;
    use tauri::window::Color;

    // 覆盖：独立 Dock 窗口始终具备透明窗口能力，标题栏与初始背景色跟随配置。
    #[test]
    fn dock_chrome_tracks_titlebar_and_transparent() {
        let glass = dock_window_chrome(false, true);
        assert!(!glass.decorations);
        assert!(glass.transparent);
        assert_eq!(glass.background, Color(0, 0, 0, 0));
        let opaque = dock_window_chrome(true, false);
        assert!(opaque.decorations);
        assert!(opaque.transparent);
        assert_eq!(opaque.background, Color(255, 255, 255, 255));
    }

    // 覆盖：只有显式请求透明时才启用透明窗口，默认不透明且使用白色背景。
    #[test]
    fn plugin_chrome_only_transparent_when_requested() {
        let opaque = plugin_window_chrome(false, false);
        assert!(!opaque.transparent);
        assert_eq!(opaque.background, Color(255, 255, 255, 255));
        let clear = plugin_window_chrome(false, true);
        assert!(clear.transparent);
        assert_eq!(clear.background, Color(0, 0, 0, 0));
    }

    // 覆盖：宿主窗口与弹窗始终不透明，即使开启圆角也不会出现透明白角。
    #[test]
    fn host_and_dialog_chrome_are_always_opaque() {
        let host = host_window_chrome();
        assert!(!host.transparent);
        assert_eq!(host.background, Color(255, 255, 255, 255));
        let dialog = dialog_window_chrome();
        assert!(!dialog.transparent);
        assert_eq!(dialog.background, Color(255, 255, 255, 255));
    }
}
