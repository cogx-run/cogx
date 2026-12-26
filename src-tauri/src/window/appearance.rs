//! Solo/Weblet 窗口背景：Webview 背景只有透明与不透明两态，颜色与透明度全部由页面 CSS 自绘。

use tauri::window::Color;

/// 计算当前窗口背景颜色：不透明为白底，透明为全透明（alpha=0）。
pub(super) fn background_color(transparent: bool) -> Color {
    if transparent {
        Color(0, 0, 0, 0)
    } else {
        Color(255, 255, 255, 255)
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::background_color;
    use tauri::window::Color;

    // 覆盖：不透明与透明两态分别转换为白底与全透明原生颜色。
    #[test]
    fn converts_window_background_to_native_color() {
        assert_eq!(background_color(false), Color(255, 255, 255, 255));
        assert_eq!(background_color(true), Color(0, 0, 0, 0));
    }
}
