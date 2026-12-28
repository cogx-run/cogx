//! 弹窗定位：按主显示器工作区的物理坐标将通知卡贴右下角向上堆叠，其余弹窗居中。

use cogx_core::address::is_notify_label;
use tauri::AppHandle;
use tauri::Manager;
use tauri::PhysicalPosition;
use tauri::Position;
use tauri::WebviewWindow;

/// 弹窗定位方式：居中显示在主显示器，或作为通知卡在主显示器工作区右下角向上堆叠。
#[derive(Debug, Clone, Copy)]
pub(super) enum DialogPlacement {
    Center,
    Notification { stack_index: usize },
}

// 统计当前已打开的通知卡数量，用于向上堆叠定位。
pub(super) fn existing_notification_count(app: &AppHandle) -> usize {
    let mut existing = 0usize;
    for label in app.webview_windows().keys() {
        if is_notify_label(label) {
            existing += 1;
        }
    }
    existing
}

// 按主显示器工作区的物理坐标定位弹窗：通知卡贴右下角并向上堆叠，其余弹窗居中。
pub(super) fn place_dialog_window(
    app: &AppHandle,
    window: &WebviewWindow,
    placement: DialogPlacement,
) {
    let Ok(Some(monitor)) = app.primary_monitor() else {
        return;
    };
    let Ok(outer) = window.outer_size() else {
        return;
    };
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let margin = if scale.is_finite() && scale > 0.0 {
        (16.0 * scale).round() as i64
    } else {
        16
    };
    let gap = if scale.is_finite() && scale > 0.0 {
        (8.0 * scale).round() as i64
    } else {
        8
    };
    let stack_index = match placement {
        DialogPlacement::Center => None,
        DialogPlacement::Notification { stack_index } => Some(stack_index as i64),
    };
    let (x, y) = dialog_position(
        i64::from(area.position.x),
        i64::from(area.position.y),
        i64::from(area.size.width),
        i64::from(area.size.height),
        i64::from(outer.width),
        i64::from(outer.height),
        margin,
        gap,
        stack_index,
    );
    let _ = window.set_position(Position::Physical(PhysicalPosition::new(x, y)));
}

// 计算弹窗在主显示器工作区内的物理坐标；stack_index 存在时按右下角向上堆叠。
#[allow(clippy::too_many_arguments)]
fn dialog_position(
    area_x: i64,
    area_y: i64,
    area_width: i64,
    area_height: i64,
    outer_width: i64,
    outer_height: i64,
    margin: i64,
    gap: i64,
    stack_index: Option<i64>,
) -> (i32, i32) {
    let (target_x, target_y) = match stack_index {
        Some(index) => (
            area_x + area_width - outer_width - margin,
            area_y + area_height - outer_height - margin - index * (outer_height + gap),
        ),
        None => (
            area_x + (area_width - outer_width) / 2,
            area_y + (area_height - outer_height) / 2,
        ),
    };
    let x = target_x.max(area_x);
    let y = target_y.max(area_y);
    (
        i32::try_from(x).unwrap_or(i32::MAX),
        i32::try_from(y).unwrap_or(i32::MAX),
    )
}

#[cfg(test)]
mod tests {
    use super::dialog_position;

    // 覆盖：通知卡落在主显示器工作区右下角，第二张在第一张上方，居中弹窗取工作区中心。
    #[test]
    fn dialog_position_places_notifications_bottom_right() {
        let first = dialog_position(0, 0, 1920, 1040, 340, 132, 16, 8, Some(0));
        assert_eq!(first, (1920 - 340 - 16, 1040 - 132 - 16));
        let second = dialog_position(0, 0, 1920, 1040, 340, 132, 16, 8, Some(1));
        assert_eq!(second.1, first.1 - (132 + 8));
        let centered = dialog_position(100, 50, 1920, 1040, 420, 256, 16, 8, None);
        assert_eq!(centered, (100 + (1920 - 420) / 2, 50 + (1040 - 256) / 2));
    }
}
