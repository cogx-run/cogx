//! 窗口控制公共操作：最小化、最大化切换、关闭与状态读取，宿主窗口与插件 Solo 窗口共用。

use tauri::WebviewWindow;

/// 最小化窗口。
pub(crate) fn minimize(window: &WebviewWindow) -> anyhow::Result<()> {
    window
        .minimize()
        .map_err(|error| anyhow::anyhow!("failed to minimize window: {error}"))
}

/// 切换最大化/还原并返回切换后的最大化状态。
pub(crate) fn toggle_maximize(window: &WebviewWindow) -> anyhow::Result<bool> {
    let maximized = is_maximized(window)?;
    if maximized {
        window
            .unmaximize()
            .map_err(|error| anyhow::anyhow!("failed to unmaximize window: {error}"))?;
    } else {
        window
            .maximize()
            .map_err(|error| anyhow::anyhow!("failed to maximize window: {error}"))?;
    }
    is_maximized(window)
}

/// 读取窗口当前是否最大化。
pub(crate) fn is_maximized(window: &WebviewWindow) -> anyhow::Result<bool> {
    window
        .is_maximized()
        .map_err(|error| anyhow::anyhow!("failed to read window state: {error}"))
}

/// 读取窗口当前是否全屏。
pub(crate) fn is_fullscreen(window: &WebviewWindow) -> anyhow::Result<bool> {
    window
        .is_fullscreen()
        .map_err(|error| anyhow::anyhow!("failed to read fullscreen state: {error}"))
}

/// 关闭窗口，走各窗口既有的关闭收尾流程。
pub(crate) fn close(window: &WebviewWindow) -> anyhow::Result<()> {
    window
        .close()
        .map_err(|error| anyhow::anyhow!("failed to close window: {error}"))
}
