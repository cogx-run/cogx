//! 窗口外观平台差异：宿主窗口 macOS 保留原生红绿灯/边框/阴影（Overlay），其他平台自绘标题栏与圆角边框；
//! dialog 窗口全平台自绘标题栏且不透明；Solo/Weblet 跟随 titlebar 与声明透明确认外观。
//! 宿主窗口、弹窗与 Weblet 均不启用透明窗口，Windows 通过窗口区域裁剪实现圆角，避免透明 WebView2 重绘闪窗；
//! 只有明确声明需要透明背景的一般插件 Solo 窗口才启用透明窗口与 `no_redirection_bitmap`。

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

/// Solo/Weblet 窗口外观：titlebar 控制原生标题栏与边框显示，transparent 控制 Webview 背景是否透明。
///
/// 只有显式声明需要透明背景的一般插件 Solo 窗口才会传入 `transparent = true` 以保留透明窗口能力；
/// 宿主窗口、Weblet 与未声明透明的一般插件始终使用不透明窗口；声明插件实际背景色由窗口层按当前状态设置。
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

/// 应用宿主窗口圆角：Windows 用窗口区域裁剪实现（不依赖透明窗口）；其他平台交给系统原生圆角。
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

// Windows 宿主窗口圆角：优先使用 Win11 的 DWM 系统圆角（不裁剪窗口区域，四角可斜向缩放）；
// 系统不支持时回退到窗口区域裁剪（Win10）。
#[cfg(target_os = "windows")]
fn apply_windows_round_region(window: &WebviewWindow) -> anyhow::Result<()> {
    use windows::Win32::Graphics::Dwm::DWMWA_WINDOW_CORNER_PREFERENCE;
    use windows::Win32::Graphics::Dwm::DWMWCP_ROUND;
    use windows::Win32::Graphics::Dwm::DwmSetWindowAttribute;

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

// Windows 10 回退方案：按窗口尺寸与 DPI 创建圆角矩形区域并应用到窗口；失败时手动释放。
#[cfg(target_os = "windows")]
fn apply_windows_round_region_fallback(window: &WebviewWindow) -> anyhow::Result<()> {
    use windows::Win32::Graphics::Gdi::CreateRoundRectRgn;
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::Graphics::Gdi::HGDIOBJ;
    use windows::Win32::Graphics::Gdi::SetWindowRgn;

    let size = window.inner_size()?;
    if size.width == 0 || size.height == 0 {
        return Ok(());
    }
    let width = i32::try_from(size.width).unwrap_or(i32::MAX);
    let height = i32::try_from(size.height).unwrap_or(i32::MAX);
    let scale = window.scale_factor()?;
    let radius = ((HOST_WINDOW_RADIUS * scale).round() as i32).max(1);
    let hwnd = window.hwnd()?;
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
    use super::plugin_window_chrome;
    use tauri::window::Color;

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
}
