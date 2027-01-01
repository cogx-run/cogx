//! 主窗位置尺寸的单位换算与恢复校验（纯计算，不依赖 Tauri 运行时）。

use cogx_core::MonitorRect;
use cogx_core::contract::MainWindowState;
use tauri::WebviewWindow;

/// 物理像素位置尺寸换算为逻辑坐标；比例或数值非法时返回 None。
pub(super) fn physical_to_logical(
    position: (i32, i32),
    size: (u32, u32),
    scale_factor: f64,
) -> Option<(f64, f64, f64, f64)> {
    if !scale_factor.is_finite() || scale_factor <= 0.0 {
        return None;
    }
    let x = f64::from(position.0) / scale_factor;
    let y = f64::from(position.1) / scale_factor;
    let width = f64::from(size.0) / scale_factor;
    let height = f64::from(size.1) / scale_factor;
    if !(x.is_finite() && y.is_finite() && width.is_finite() && height.is_finite())
        || width <= 0.0
        || height <= 0.0
    {
        return None;
    }
    Some((x, y, width, height))
}

/// 读取窗口当前逻辑几何（x, y, 宽, 高）；任一步失败返回 None。
pub(super) fn read_window_rect(window: &WebviewWindow) -> Option<(f64, f64, f64, f64)> {
    let position = window.outer_position().ok()?;
    let size = window.inner_size().ok()?;
    let scale_factor = window.scale_factor().ok()?;
    physical_to_logical(
        (position.x, position.y),
        (size.width, size.height),
        scale_factor,
    )
}

/// 显示器物理几何换算为逻辑可用区域；比例或数值非法时返回 None。
pub(super) fn logical_monitor_rect(
    position: (i32, i32),
    size: (u32, u32),
    scale_factor: f64,
) -> Option<MonitorRect> {
    let (x, y, width, height) = physical_to_logical(position, size, scale_factor)?;
    Some(MonitorRect {
        x,
        y,
        width,
        height,
    })
}

/// 计算窗口在指定工作区内的居中物理坐标（窗口中心与工作区中心重合）。
///
/// 窗口比工作区大时结果会小于工作区原点，此时收回工作区左上角，避免出现负偏移。
pub(super) fn centered_window_position(
    area_position: (i32, i32),
    area_size: (u32, u32),
    window_size: (u32, u32),
) -> (i32, i32) {
    let area_x = i64::from(area_position.0);
    let area_y = i64::from(area_position.1);
    let centered_x = area_x + (i64::from(area_size.0) - i64::from(window_size.0)) / 2;
    let centered_y = area_y + (i64::from(area_size.1) - i64::from(window_size.1)) / 2;
    let x = i32::try_from(centered_x.max(area_x)).unwrap_or(i32::MAX);
    let y = i32::try_from(centered_y.max(area_y)).unwrap_or(i32::MAX);
    (x, y)
}

/// 恢复前校验主窗状态：数值非法或完全不与任何显示器相交时返回 None（使用默认尺寸居中）。
pub(super) fn restore_main_window_state(
    state: &MainWindowState,
    monitors: &[MonitorRect],
) -> Option<MainWindowState> {
    if !(state.x.is_finite() && state.y.is_finite() && state.w.is_finite() && state.h.is_finite()) {
        return None;
    }
    if state.w <= 0.0 || state.h <= 0.0 {
        return None;
    }
    let mut candidate = *state;
    if monitors.is_empty() {
        candidate.fit_to_monitors(monitors);
        return Some(candidate);
    }
    let visible = monitors.iter().any(|monitor| {
        let overlap_width =
            (candidate.x + candidate.w).min(monitor.x + monitor.width) - candidate.x.max(monitor.x);
        let overlap_height = (candidate.y + candidate.h).min(monitor.y + monitor.height)
            - candidate.y.max(monitor.y);
        overlap_width > 0.0 && overlap_height > 0.0
    });
    if !visible {
        return None;
    }
    candidate.fit_to_monitors(monitors);
    Some(candidate)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
