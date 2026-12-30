use super::super::SoloAppearancePatch;
use super::super::load_solo_state;
use super::super::save_solo_state;
use super::super::solo_state_path;
use crate::contract::PluginId;
use crate::contract::SoloMeta;
use crate::contract::SoloWindowState;
use crate::test_support::create_temp_root;
use cogx_fs as fs;

// 覆盖：首次打开按 meta.solo 初始化标题栏与透明开关，尺寸受最小尺寸约束。
#[test]
fn initial_state_uses_meta_defaults() {
    let meta = SoloMeta {
        width: 300,
        height: 240,
        min_width: 320,
        min_height: 200,
        titlebar: false,
        resizable: true,
        transparent: true,
    };
    let state = SoloWindowState::initial(&meta, &[]);
    // 独立窗口统一最小宽度 360，低于该值的 meta 声明会被抬到 360。
    assert_eq!(state.width, 360.0);
    assert_eq!(state.height, 240.0);
    assert!(!state.titlebar);
    assert!(state.transparent);
    assert!(!state.always_on_top);
    assert!(!state.click_through);
}

// 覆盖：外观局部更新只改出现字段，Weblet 与一般插件使用同一规则。
#[test]
fn applies_partial_appearance_patch() -> anyhow::Result<()> {
    let mut state = SoloWindowState::default();
    let patch = SoloAppearancePatch {
        always_on_top: Some(true),
        click_through: None,
        titlebar: Some(false),
        transparent: Some(true),
        show_in_taskbar: Some(true),
    };
    state.apply_appearance(&patch)?;
    assert!(state.always_on_top);
    assert!(!state.click_through);
    assert!(!state.titlebar);
    assert!(state.transparent);

    let next = SoloAppearancePatch {
        click_through: Some(true),
        ..SoloAppearancePatch::default()
    };
    state.apply_appearance(&next)?;
    assert!(state.click_through);
    assert!(!state.titlebar);
    assert!(state.transparent);
    Ok(())
}

// 覆盖：保存与读取往返保留新字段，旧状态文件里的已删除字段被忽略。
#[test]
fn saves_and_loads_new_state_fields() -> anyhow::Result<()> {
    let root = create_temp_root("cogx-solo-state")?;
    let plugin_id = PluginId::parse("local.demo")?;
    let state = SoloWindowState {
        x: 10.0,
        y: 20.0,
        width: 400.0,
        height: 520.0,
        always_on_top: true,
        click_through: false,
        titlebar: false,
        transparent: true,
        show_in_taskbar: true,
    };
    save_solo_state(&root, &plugin_id, &state)?;
    let loaded =
        load_solo_state(&root, &plugin_id).ok_or_else(|| anyhow::anyhow!("missing state"))?;
    assert_eq!(loaded, state);

    // 旧版状态文件含 frame/opacity/background_color，缺少新字段时按默认值补齐。
    let path = solo_state_path(&root, &plugin_id);
    fs::write(
        &path,
        r##"{"solo_window":{"x":1,"y":2,"width":300,"height":400,"frame":false,"opacity":0.5,"background_color":"#112233"}}"##,
    )?;
    let legacy =
        load_solo_state(&root, &plugin_id).ok_or_else(|| anyhow::anyhow!("missing legacy"))?;
    assert_eq!(legacy.x, 1.0);
    assert!(legacy.titlebar);
    assert!(!legacy.transparent);
    Ok(())
}
