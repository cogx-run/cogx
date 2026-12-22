use super::super::SoloAppearancePatch;
use super::super::load_solo_state;
use super::super::parse_hex_color;
use super::super::save_solo_state;
use super::super::solo_state_path;
use crate::contract::PluginId;
use crate::contract::SoloWindowState;
use crate::test_support::create_temp_root;
use cogx_fs as fs;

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
    use super::super::WindowBackground;
    use super::super::resolve_window_background;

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
