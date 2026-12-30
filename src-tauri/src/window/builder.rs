//! 宿主窗口构建：统一外链本地服务、禁用浏览器快捷键与系统拖放，并按平台应用外壳。

use cogx_core::contract::MainWindowState;
use tauri::AppHandle;

/// 独立 Dock 窗口外观参数：系统标题栏与透明背景。
#[derive(Debug, Clone, Copy)]
pub(crate) struct DockWindowOptions {
    /// 是否显示系统标题栏与边框。
    pub titlebar: bool,
    /// 是否启用透明背景与毛玻璃。
    pub transparent: bool,
}

/// 宿主窗口构建参数：统一外链本地服务、禁用浏览器快捷键与系统拖放，并按平台应用外壳。
pub(crate) struct HostWindowOptions {
    pub label: String,
    pub url: String,
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub min_size: Option<(f64, f64)>,
    pub placement: Option<MainWindowState>,
    /// 独立 Dock 窗口外观；为空表示普通宿主窗口。
    pub dock: Option<DockWindowOptions>,
}

// 统一创建宿主窗口：有恢复状态时按逻辑坐标还原尺寸位置并最大化，最后应用圆角与焦点。
pub(crate) fn build_host_window(
    app: &AppHandle,
    options: HostWindowOptions,
) -> anyhow::Result<tauri::WebviewWindow> {
    let parsed = options
        .url
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid window url {}: {error}", options.url))?;
    let chrome = match options.dock {
        Some(dock) => crate::platform::window::dock_window_chrome(dock.titlebar, dock.transparent),
        None => crate::platform::window::host_window_chrome(),
    };
    let mut builder = tauri::WebviewWindowBuilder::new(
        app,
        options.label.as_str(),
        tauri::WebviewUrl::External(parsed),
    )
    .title(options.title)
    .resizable(true)
    .decorations(chrome.decorations)
    .transparent(chrome.transparent)
    .background_color(chrome.background)
    .browser_accelerator_keys(false)
    .zoom_hotkeys_enabled(false)
    .skip_taskbar(false)
    .disable_drag_drop_handler();
    if chrome.transparent {
        builder = builder.no_redirection_bitmap(true);
    }
    if let Some((width, height)) = options.min_size {
        builder = builder.min_inner_size(width, height);
    }
    #[cfg(target_os = "macos")]
    {
        if chrome.overlay_titlebar {
            builder = builder
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true);
        }
    }
    if let Some(shadow) = chrome.shadow {
        builder = builder.shadow(shadow);
    }
    match &options.placement {
        Some(state) => {
            builder = builder
                .inner_size(state.w, state.h)
                .position(state.x, state.y);
        }
        None => {
            builder = builder.inner_size(options.width, options.height);
        }
    }
    let window = builder.build()?;
    if options.dock.is_none() {
        crate::platform::window::apply_host_window_corners(&window);
    }
    if let Some(state) = options.placement
        && state.maximized
    {
        let _ = window.maximize();
    }
    let _ = window.set_focus();
    Ok(window)
}
