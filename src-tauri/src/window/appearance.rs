//! Solo/Weblet 窗口背景：把背景色与透明度换算为原生窗口颜色，不注入页面样式。

use cogx_core::window_state::resolve_window_background;
use tauri::window::Color;

/// 计算当前窗口背景颜色（RGBA）；透明背景由 alpha=0 表达，页面背景由插件自己控制。
pub(super) fn background_color(
    opacity: f64,
    background_color: Option<&str>,
    transparent_default: bool,
) -> Color {
    let background = resolve_window_background(opacity, background_color, transparent_default);
    Color(
        background.red,
        background.green,
        background.blue,
        background.alpha,
    )
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::background_color;
    use tauri::window::Color;

    // 覆盖：显式背景色、默认白底与透明默认三种情况转换为原生窗口 RGBA。
    #[test]
    fn converts_window_background_to_native_color() {
        assert_eq!(
            background_color(0.5, Some("#a1b2c3"), true),
            Color(0xa1, 0xb2, 0xc3, 128)
        );
        assert_eq!(
            background_color(1.0, None, false),
            Color(255, 255, 255, 255)
        );
        assert_eq!(background_color(0.2, None, true), Color(0, 0, 0, 0));
    }
}
