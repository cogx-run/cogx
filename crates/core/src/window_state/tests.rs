// Solo 窗口状态单元测试：覆盖初始布局、出屏收回、尺寸约束、磁盘读写与损坏回退。

use std::fs;

use super::MonitorRect;
use super::SoloAppearancePatch;
use super::SoloSizeConstraints;
use super::load_solo_state;
use super::parse_hex_color;
use super::save_solo_state;
use super::solo_state_path;
use crate::contract::MainWindowState;
use crate::contract::PluginId;
use crate::contract::SoloMeta;
use crate::contract::SoloWindowState;
use crate::test_support::create_temp_root;

// 构造测试用 meta：默认 360x480、min 200x200、无边框。
fn sample_meta(width: u32, height: u32, min_width: u32, min_height: u32) -> SoloMeta {
    SoloMeta {
        width,
        height,
        min_width,
        min_height,
        frame: false,
        transparent: false,
    }
}

// 构造主显示器：0,0 起 1920x1080。
fn primary_monitor() -> MonitorRect {
    MonitorRect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    }
}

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
    assert_eq!(tiny.width, 200.0);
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
    assert_eq!(no_monitor.width, 200.0);
    assert_eq!(no_monitor.height, 4096.0);
}

// 覆盖：sanitize 规整透明度边界、非有限值与颜色格式。
#[test]
fn sanitizes_opacity_and_background_color_values() {
    let mut state = SoloWindowState {
        x: 0.0,
        y: 0.0,
        width: 360.0,
        height: 480.0,
        always_on_top: false,
        click_through: false,
        frame: false,
        opacity: -0.5,
        background_color: Some(" #a1b2c3 ".to_string()),
    };
    state.sanitize();
    assert_eq!(state.opacity, 0.0);
    assert_eq!(state.background_color.as_deref(), Some("#A1B2C3"));

    state.opacity = 2.5;
    state.background_color = Some("blue".to_string());
    state.sanitize();
    assert_eq!(state.opacity, 1.0);
    assert_eq!(state.background_color, None);

    state.opacity = f64::NAN;
    state.background_color = Some("#12345".to_string());
    state.sanitize();
    assert_eq!(state.opacity, 1.0);
    assert_eq!(state.background_color, None);

    state.opacity = f64::INFINITY;
    state.background_color = Some("#GGGGGG".to_string());
    state.sanitize();
    assert_eq!(state.opacity, 1.0);
    assert_eq!(state.background_color, None);
}

// 覆盖：外观局部更新只改出现字段，颜色规整大写，Weblet 忽略边框修改。
#[test]
fn applies_partial_appearance_patch() -> anyhow::Result<()> {
    let mut state = SoloWindowState::default();
    let patch = SoloAppearancePatch {
        always_on_top: Some(true),
        click_through: None,
        frame: Some(true),
        opacity: Some(0.6),
        background_color: Some(Some(" #a1b2c3 ".to_string())),
    };
    state.apply_appearance(&patch, false)?;
    assert!(state.always_on_top);
    assert!(!state.click_through);
    assert!(state.frame);
    assert_eq!(state.opacity, 0.6);
    assert_eq!(state.background_color.as_deref(), Some("#A1B2C3"));

    let clear = SoloAppearancePatch {
        background_color: Some(None),
        click_through: Some(true),
        ..SoloAppearancePatch::default()
    };
    state.apply_appearance(&clear, false)?;
    assert_eq!(state.background_color, None);
    assert!(state.click_through);
    assert_eq!(state.opacity, 0.6);

    let frame_patch = SoloAppearancePatch {
        frame: Some(false),
        ..SoloAppearancePatch::default()
    };
    state.apply_appearance(&frame_patch, true)?;
    assert!(state.frame);
    Ok(())
}

// 覆盖：外观校验拒绝越界透明度和非法颜色，且失败时不产生部分写入。
#[test]
fn rejects_invalid_appearance_patch() {
    let mut state = SoloWindowState::default();
    for opacity in [0.05, 1.5, f64::NAN] {
        let patch = SoloAppearancePatch {
            always_on_top: Some(true),
            opacity: Some(opacity),
            ..SoloAppearancePatch::default()
        };
        assert!(state.apply_appearance(&patch, false).is_err());
        assert!(!state.always_on_top);
        assert_eq!(state.opacity, 1.0);
    }
    let bad_color = SoloAppearancePatch {
        opacity: Some(0.5),
        background_color: Some(Some("blue".to_string())),
        ..SoloAppearancePatch::default()
    };
    assert!(state.apply_appearance(&bad_color, false).is_err());
    assert_eq!(state.opacity, 1.0);
    assert_eq!(state.background_color, None);
}

// 覆盖：解析 #RRGGBB 颜色为 RGB 分量，非法输入返回 None。
#[test]
fn parses_hex_color_components() {
    assert_eq!(parse_hex_color("#0a1B2c"), Some((10, 27, 44)));
    assert_eq!(parse_hex_color(" #ffffff "), Some((255, 255, 255)));
    assert_eq!(parse_hex_color("red"), None);
    assert_eq!(parse_hex_color("#12345"), None);
    assert_eq!(parse_hex_color("#GGGGGG"), None);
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
    assert_eq!(state.h, 480.0);
    assert_eq!(state.x, 0.0);
    assert_eq!(state.y, 600.0);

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

// 覆盖：加载与保存时都执行外观清洗，越界透明度与非法颜色被规整。
#[test]
fn sanitizes_state_on_load_and_save() -> anyhow::Result<()> {
    let root = create_temp_root("solo-sanitize-io")?;
    let workspace = root.join("workspace");
    let plugin_id = PluginId::parse("local.glass")?;
    let path = solo_state_path(&workspace, &plugin_id);
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("missing state directory"))?;
    fs::create_dir_all(parent)?;
    fs::write(
        &path,
        r##"{"solo_window":{"opacity":3.5,"background_color":"#ff00aa"}}"##,
    )?;
    let loaded = load_solo_state(&workspace, &plugin_id)
        .ok_or_else(|| anyhow::anyhow!("solo state missing"))?;
    assert_eq!(loaded.opacity, 1.0);
    assert_eq!(loaded.background_color.as_deref(), Some("#FF00AA"));

    fs::write(
        &path,
        r#"{"solo_window":{"opacity":0.5,"background_color":"red"}}"#,
    )?;
    let cleared = load_solo_state(&workspace, &plugin_id)
        .ok_or_else(|| anyhow::anyhow!("solo state missing"))?;
    assert_eq!(cleared.opacity, 0.5);
    assert_eq!(cleared.background_color, None);

    let dirty = SoloWindowState {
        x: 10.0,
        y: 20.0,
        width: 360.0,
        height: 480.0,
        always_on_top: false,
        click_through: false,
        frame: false,
        opacity: -1.0,
        background_color: Some(" #00ff00 ".to_string()),
    };
    save_solo_state(&workspace, &plugin_id, &dirty)?;
    let saved = load_solo_state(&workspace, &plugin_id)
        .ok_or_else(|| anyhow::anyhow!("solo state missing"))?;
    assert_eq!(saved.opacity, 0.0);
    assert_eq!(saved.background_color.as_deref(), Some("#00FF00"));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：状态文件按插件标识落盘、可读回，文件内不重复存 plugin_id，损坏或缺失返回 None。
#[test]
fn saves_and_loads_solo_state() -> anyhow::Result<()> {
    let root = create_temp_root("solo-state")?;
    let workspace = root.join("workspace");
    fs::create_dir_all(&workspace)?;
    let plugin_id = PluginId::parse("local.widget")?;
    assert!(load_solo_state(&workspace, &plugin_id).is_none());

    let state = SoloWindowState {
        x: 120.5,
        y: 80.5,
        width: 360.0,
        height: 480.0,
        always_on_top: true,
        click_through: true,
        frame: true,
        opacity: 0.8,
        background_color: Some("#112233".to_string()),
    };
    save_solo_state(&workspace, &plugin_id, &state)?;
    let path = solo_state_path(&workspace, &plugin_id);
    assert!(path.ends_with("local.widget.json"));
    let raw = fs::read_to_string(&path)?;
    let value: serde_json::Value = serde_json::from_str(&raw)?;
    assert!(value.get("plugin_id").is_none());
    let solo_window = value
        .get("solo_window")
        .and_then(|item| item.as_object())
        .ok_or_else(|| anyhow::anyhow!("missing solo_window"))?;
    assert_eq!(
        solo_window
            .get("background_color")
            .and_then(|item| item.as_str()),
        Some("#112233")
    );
    assert_eq!(load_solo_state(&workspace, &plugin_id), Some(state));

    fs::write(&path, "{broken")?;
    assert!(load_solo_state(&workspace, &plugin_id).is_none());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：窗口背景透明度只折算为背景色 alpha，透明插件无颜色时保持全透明。
#[test]
fn resolves_window_background_rgba() {
    use super::WindowBackground;
    use super::resolve_window_background;

    assert_eq!(
        resolve_window_background(0.5, Some("#112233"), false),
        WindowBackground {
            red: 0x11,
            green: 0x22,
            blue: 0x33,
            alpha: 128,
        }
    );
    assert_eq!(
        resolve_window_background(0.8, None, false),
        WindowBackground {
            red: 255,
            green: 255,
            blue: 255,
            alpha: 204,
        }
    );
    assert_eq!(
        resolve_window_background(0.3, None, true),
        WindowBackground {
            red: 0,
            green: 0,
            blue: 0,
            alpha: 0,
        }
    );
    assert_eq!(
        resolve_window_background(f64::NAN, Some("bad"), false).alpha,
        255
    );
}
