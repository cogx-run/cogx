use super::super::MonitorRect;
use super::super::SoloSizeConstraints;
use super::primary_monitor;
use super::sample_meta;
use crate::contract::MainWindowState;
use crate::contract::SoloWindowState;

// 覆盖：首次打开按 meta 尺寸并居中，过小或过大的尺寸被夹到约束内。
#[test]
fn initial_state_centers_and_clamps_size() {
    let meta = sample_meta(400, 300, 200, 200);
    let state = SoloWindowState::initial(&meta, &[primary_monitor()]);
    assert_eq!(state.width, 400.0);
    assert_eq!(state.height, 300.0);
    assert_eq!(state.x, 760.0);
    assert_eq!(state.y, 390.0);
    assert!(!state.always_on_top);
    assert!(!state.click_through);

    let tiny = SoloWindowState::initial(&sample_meta(50, 50, 200, 220), &[primary_monitor()]);
    assert_eq!(tiny.width, 360.0);
    assert_eq!(tiny.height, 220.0);

    let huge = SoloWindowState::initial(&sample_meta(5000, 5000, 200, 200), &[]);
    assert_eq!(huge.width, 4096.0);
    assert_eq!(huge.height, 4096.0);
    assert_eq!(huge.x, 0.0);
    assert_eq!(huge.y, 0.0);
}

// 覆盖：窗口完全在屏外时被收回到主显示器内并居中边缘夹紧。
#[test]
fn brings_offscreen_window_back_inside() {
    let constraints = SoloSizeConstraints::from_meta(&sample_meta(360, 480, 200, 200));
    let mut state = SoloWindowState {
        x: 3000.0,
        y: 2000.0,
        width: 400.0,
        height: 300.0,
        always_on_top: true,
        click_through: true,
        ..SoloWindowState::default()
    };
    let changed = state.fit_to_monitors(&constraints, &[primary_monitor()]);
    assert!(changed);
    assert_eq!(state.x, 1520.0);
    assert_eq!(state.y, 780.0);
    // 置顶与穿透标记保持不变
    assert!(state.always_on_top);
    assert!(state.click_through);

    let mut negative = SoloWindowState {
        x: -500.0,
        y: -600.0,
        width: 400.0,
        height: 300.0,
        always_on_top: false,
        click_through: false,
        ..SoloWindowState::default()
    };
    assert!(negative.fit_to_monitors(&constraints, &[primary_monitor()]));
    assert_eq!(negative.x, 0.0);
    assert_eq!(negative.y, 0.0);
}

// 覆盖：在多显示器场景优先保留当前所在屏幕；两屏之间无交集时回落主屏。
#[test]
fn chooses_overlapping_monitor_and_falls_back_to_primary() {
    let left = MonitorRect {
        x: -1920.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };
    let right = MonitorRect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };
    let constraints = SoloSizeConstraints::from_meta(&sample_meta(360, 480, 200, 200));
    let monitors = [right, left];

    let mut on_left = SoloWindowState {
        x: -500.0,
        y: 100.0,
        width: 400.0,
        height: 300.0,
        always_on_top: false,
        click_through: false,
        ..SoloWindowState::default()
    };
    assert!(!on_left.fit_to_monitors(&constraints, &monitors));
    assert_eq!(on_left.x, -500.0);
    assert_eq!(on_left.y, 100.0);

    let mut gap = SoloWindowState {
        x: -2500.0,
        y: 2000.0,
        width: 400.0,
        height: 300.0,
        always_on_top: false,
        click_through: false,
        ..SoloWindowState::default()
    };
    // 主屏是 monitors[0]（right），窗口被收回 right 内
    assert!(gap.fit_to_monitors(&constraints, &monitors));
    assert_eq!(gap.x, 0.0);
    assert_eq!(gap.y, 780.0);
}

// 覆盖：窗口超出显示器尺寸时先收缩再定位；无显示器仅做尺寸规整。
#[test]
fn shrinks_oversized_window_and_handles_empty_monitors() {
    let constraints = SoloSizeConstraints::from_meta(&sample_meta(360, 480, 200, 200));
    let small = MonitorRect {
        x: 10.0,
        y: 20.0,
        width: 500.0,
        height: 400.0,
    };
    let mut state = SoloWindowState {
        x: 999.0,
        y: -50.0,
        width: 800.0,
        height: 700.0,
        always_on_top: false,
        click_through: false,
        ..SoloWindowState::default()
    };
    assert!(state.fit_to_monitors(&constraints, &[small]));
    assert_eq!(state.width, 500.0);
    assert_eq!(state.height, 400.0);
    assert_eq!(state.x, 10.0);
    assert_eq!(state.y, 20.0);

    let mut no_monitor = SoloWindowState {
        x: 123.0,
        y: 456.0,
        width: 50.0,
        height: 99999.0,
        always_on_top: false,
        click_through: false,
        ..SoloWindowState::default()
    };
    assert!(no_monitor.fit_to_monitors(&constraints, &[]));
    assert_eq!(no_monitor.x, 123.0);
    assert_eq!(no_monitor.y, 456.0);
    assert_eq!(no_monitor.width, 360.0);
    assert_eq!(no_monitor.height, 4096.0);
}

// 覆盖：居中计算把窗口放到显示器中央，超出显示器尺寸时先收缩。
#[test]
fn centers_window_on_monitor_and_shrinks_oversized() {
    let monitor = MonitorRect {
        x: 100.0,
        y: 50.0,
        width: 1000.0,
        height: 800.0,
    };
    let mut state = SoloWindowState {
        x: 5000.0,
        y: -300.0,
        width: 400.0,
        height: 300.0,
        ..SoloWindowState::default()
    };
    assert!(state.center_on(&monitor));
    assert_eq!(state.x, 400.0);
    assert_eq!(state.y, 300.0);
    assert_eq!(state.width, 400.0);
    assert_eq!(state.height, 300.0);

    let oversized = SoloWindowState {
        x: 0.0,
        y: 0.0,
        width: 2000.0,
        height: 900.0,
        ..SoloWindowState::default()
    };
    let mut shrinking = oversized.clone();
    assert!(shrinking.center_on(&monitor));
    assert_eq!(shrinking.width, 1000.0);
    assert_eq!(shrinking.height, 800.0);
    assert_eq!(shrinking.x, 100.0);
    assert_eq!(shrinking.y, 50.0);

    let invalid = MonitorRect {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    };
    let mut untouched = state.clone();
    assert!(!untouched.center_on(&invalid));
    assert_eq!(untouched, state);
}

// 覆盖：主窗状态越界时收回主显示器并夹紧到允许尺寸；合法状态保持不变。
#[test]
fn main_window_state_fits_to_monitors() {
    let primary = MonitorRect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };
    let secondary = MonitorRect {
        x: 1920.0,
        y: 0.0,
        width: 1280.0,
        height: 720.0,
    };
    let monitors = [primary, secondary];

    let mut state = MainWindowState {
        x: 5000.0,
        y: 5000.0,
        w: 6000.0,
        h: 100.0,
        maximized: false,
    };
    assert!(state.fit_to_monitors(&monitors));
    assert_eq!(state.w, 1920.0);
    assert_eq!(state.h, 280.0);
    assert_eq!(state.x, 0.0);
    assert_eq!(state.y, 800.0);

    // 高于最小尺寸的合法小窗（360×300）保持原样，不被错误抬升到 480。
    let mut compact = MainWindowState {
        x: 40.0,
        y: 60.0,
        w: 360.0,
        h: 300.0,
        maximized: false,
    };
    assert!(!compact.fit_to_monitors(&monitors));
    assert_eq!(compact.w, 360.0);
    assert_eq!(compact.h, 300.0);

    let mut inside = MainWindowState {
        x: 100.0,
        y: 100.0,
        w: 800.0,
        h: 600.0,
        maximized: true,
    };
    assert!(!inside.fit_to_monitors(&monitors));
    assert_eq!(inside.x, 100.0);
    assert_eq!(inside.w, 800.0);
    assert!(inside.maximized);

    let mut secondary_window = MainWindowState {
        x: 2800.0,
        y: 100.0,
        w: 800.0,
        h: 500.0,
        maximized: false,
    };
    assert!(secondary_window.fit_to_monitors(&monitors));
    assert_eq!(secondary_window.x, 2400.0);
    assert_eq!(secondary_window.y, 100.0);
    assert_eq!(secondary_window.w, 800.0);
    assert_eq!(secondary_window.h, 500.0);
}
