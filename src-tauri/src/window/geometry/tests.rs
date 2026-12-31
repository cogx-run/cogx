// 主窗几何换算与恢复校验单元测试。

use cogx_core::MonitorRect;
use cogx_core::contract::MainWindowState;

use super::logical_monitor_rect;
use super::physical_to_logical;
use super::restore_main_window_state;

// 构造一台 1920×1080 主显示器与一台右侧 1280×720 显示器。
fn monitors() -> Vec<MonitorRect> {
    vec![
        MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        },
        MonitorRect {
            x: 1920.0,
            y: 0.0,
            width: 1280.0,
            height: 720.0,
        },
    ]
}

// 覆盖：物理像素按缩放比例换算为逻辑坐标，非法比例与零尺寸返回 None。
#[test]
fn converts_physical_geometry_to_logical() {
    assert_eq!(
        physical_to_logical((200, 100), (1600, 1200), 2.0),
        Some((100.0, 50.0, 800.0, 600.0))
    );
    assert_eq!(physical_to_logical((0, 0), (100, 100), 0.0), None);
    assert_eq!(physical_to_logical((0, 0), (100, 100), f64::NAN), None);
    assert_eq!(physical_to_logical((0, 0), (0, 100), 1.0), None);
    let rect = logical_monitor_rect((0, 0), (3840, 2160), 2.0);
    assert_eq!(
        rect,
        Some(MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        })
    );
}

// 覆盖：合法状态原样恢复；越界或尺寸过大时收回屏内；出屏与非法数值回退默认。
#[test]
fn restores_or_rejects_main_window_state() {
    let list = monitors();
    let valid = MainWindowState {
        x: 100.0,
        y: 80.0,
        w: 1200.0,
        h: 800.0,
        maximized: true,
    };
    let restored = restore_main_window_state(&valid, &list);
    assert_eq!(restored, Some(valid));

    let oversized = MainWindowState {
        x: 10.0,
        y: 10.0,
        w: 6000.0,
        h: 100.0,
        maximized: false,
    };
    let fitted = restore_main_window_state(&oversized, &list);
    let fitted = fitted.unwrap_or_else(|| panic!("oversized state should fit"));
    assert_eq!(fitted.w, 1920.0);
    assert_eq!(fitted.h, 280.0);
    assert_eq!(fitted.x, 0.0);
    assert_eq!(fitted.y, 10.0);

    // 300px 高的合法小窗按原尺寸恢复，不再被抬升到 480。
    let compact = MainWindowState {
        x: 40.0,
        y: 60.0,
        w: 360.0,
        h: 300.0,
        maximized: false,
    };
    assert_eq!(restore_main_window_state(&compact, &list), Some(compact));

    let offscreen = MainWindowState {
        x: 5000.0,
        y: 5000.0,
        w: 1200.0,
        h: 800.0,
        maximized: false,
    };
    assert_eq!(restore_main_window_state(&offscreen, &list), None);

    let invalid = MainWindowState {
        x: f64::NAN,
        y: 0.0,
        w: 1000.0,
        h: 700.0,
        maximized: false,
    };
    assert_eq!(restore_main_window_state(&invalid, &list), None);
    let zero = MainWindowState {
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 700.0,
        maximized: false,
    };
    assert_eq!(restore_main_window_state(&zero, &list), None);

    // 无显示器信息时保留合法几何，仅规整尺寸。
    let without_monitors = restore_main_window_state(&oversized, &[]);
    let without_monitors = without_monitors.unwrap_or_else(|| panic!("should keep geometry"));
    assert_eq!(without_monitors.w, 4096.0);
    assert_eq!(without_monitors.h, 280.0);
}
