//! 窗口外观平台差异：宿主窗口 macOS 保留原生红绿灯/边框/阴影（Overlay），其他平台自绘标题栏与方形边框；
//! dialog 窗口全平台自绘标题栏；Solo/Weblet 跟随 titlebar 与 transparent 设置。
//! 所有透明窗口在创建时统一开启 `no_redirection_bitmap`，Windows 上可避免重绘时透出桌面造成闪窗。

use tauri::window::Color;

/// 平台窗口外观参数：由窗口层读取后应用到 WebviewWindowBuilder。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowChrome {
    /// 是否保留系统原生边框与标题栏。
    pub decorations: bool,
    /// 是否启用无边框窗口阴影；None 表示使用 Tauri 默认值。
    pub shadow: Option<bool>,
    /// 是否启用透明窗口绘制。
    pub transparent: bool,
    /// Webview 背景色：宿主与透明插件为全透明，不透明插件为白色。
    pub background: Color,
    /// macOS 是否使用 Overlay 标题栏保留原生红绿灯。
    pub overlay_titlebar: bool,
}

/// 宿主窗口外观：macOS 用 Overlay 保留原生红绿灯/边框/阴影；Windows/Linux 自绘方形边框与标题栏。
pub fn host_window_chrome() -> WindowChrome {
    #[cfg(target_os = "macos")]
    {
        WindowChrome {
            decorations: true,
            shadow: None,
            transparent: true,
            background: Color(0, 0, 0, 0),
            overlay_titlebar: true,
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        WindowChrome {
            decorations: false,
            shadow: Some(false),
            transparent: true,
            background: Color(0, 0, 0, 0),
            overlay_titlebar: false,
        }
    }
}

/// dialog 窗口外观：全平台透明无边框，自绘标题栏（仅关闭按钮）。
pub fn dialog_window_chrome() -> WindowChrome {
    #[cfg(target_os = "windows")]
    {
        WindowChrome {
            decorations: false,
            shadow: Some(false),
            transparent: true,
            background: Color(0, 0, 0, 0),
            overlay_titlebar: false,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        WindowChrome {
            decorations: false,
            shadow: None,
            transparent: true,
            background: Color(0, 0, 0, 0),
            overlay_titlebar: false,
        }
    }
}

/// Solo/Weblet 窗口外观：titlebar 控制原生标题栏与边框显示，transparent 控制 Webview 背景是否透明。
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
        transparent: true,
        background,
        overlay_titlebar: false,
    }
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
