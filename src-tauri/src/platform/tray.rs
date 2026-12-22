//! 平台能力：托盘左右键策略。业务层只构建菜单与响应动作，平台差异收口在这里。

use tauri::Wry;
use tauri::tray::TrayIconBuilder;
use tauri::tray::TrayIconEvent;

/// 按当前平台设置托盘左右键是否弹出菜单：macOS 左右键都出菜单，Windows 左键留给主窗唤醒。
pub fn configure_click_policy(builder: TrayIconBuilder<Wry>) -> TrayIconBuilder<Wry> {
    #[cfg(target_os = "macos")]
    {
        builder
            .show_menu_on_left_click(true)
            .show_menu_on_right_click(true)
    }
    #[cfg(target_os = "windows")]
    {
        builder
            .show_menu_on_left_click(false)
            .show_menu_on_right_click(true)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        builder
    }
}

/// 判断托盘事件是否应唤醒主窗：Windows 左键抬起触发，其它平台不处理。
pub fn is_wake_click(event: &TrayIconEvent) -> bool {
    #[cfg(target_os = "windows")]
    {
        matches!(
            event,
            TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            }
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = event;
        false
    }
}
