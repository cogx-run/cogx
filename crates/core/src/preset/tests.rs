// 场景预设存储与校验单元测试：覆盖短 ID 分配回收、校验、持久化与损坏容错。

use cogx_fs as fs;

use super::PresetStore;
use crate::contract::ErrorCode;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PresetId;
use crate::contract::PresetInput;
use crate::contract::PresetLayout;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;

// 构造指定布局的空槽位输入。
fn empty_input(layout: PresetLayout, name: &str) -> PresetInput {
    PresetInput {
        preset_id: None,
        name: name.to_string(),
        mode: PluginMode::Dock,
        layout,
        panel_slots: vec![None; layout.slot_count()],
        solo_slots: Vec::new(),
    }
}

// 覆盖：预设短 ID 按工作区短 ID 规则解析、按最小可用值分配。
#[test]
fn preset_id_parses_and_allocates_lowest_available() -> anyhow::Result<()> {
    assert_eq!(PresetId::parse("p-00")?.as_str(), "p-00");
    assert_eq!(PresetId::parse("p-zz")?.as_str(), "p-zz");
    assert!(PresetId::parse("w-00").is_err());
    assert!(PresetId::parse("p-0").is_err());
    assert!(PresetId::parse("p-0A").is_err());

    let used = vec![PresetId::parse("p-00")?, PresetId::parse("p-01")?];
    assert_eq!(PresetId::allocate(&used)?.as_str(), "p-02");
    assert_eq!(PresetId::allocate(&[])?.as_str(), "p-00");
    Ok(())
}

// 覆盖：新建按最小可用分配 ID，更新保留 ID，删除后回收 ID，写盘可重新加载。
#[test]
fn saves_updates_deletes_and_persists_presets() -> anyhow::Result<()> {
    let root = create_temp_root("preset-store")?;
    let path = root.join("presets.json");
    let mut store = PresetStore::load(path.clone());
    assert!(store.presets().is_empty());

    let mut input = empty_input(PresetLayout::Two, "办公");
    input.panel_slots[0] = Some(PluginId::parse("local.a")?);
    let first = store.save(input)?;
    assert_eq!(first.preset_id.as_str(), "p-00");

    let mut second_input = empty_input(PresetLayout::Three, "三分");
    second_input.mode = PluginMode::Solo;
    second_input.panel_slots[1] = Some(PluginId::parse("local.b")?);
    second_input.solo_slots = vec![PluginId::parse("local.c")?];
    let second = store.save(second_input)?;
    assert_eq!(second.preset_id.as_str(), "p-01");

    let mut update = empty_input(PresetLayout::Two, "办公改");
    update.preset_id = Some(first.preset_id.clone());
    update.panel_slots[0] = Some(PluginId::parse("local.a")?);
    let updated = store.save(update)?;
    assert_eq!(updated.preset_id.as_str(), "p-00");
    assert_eq!(updated.name, "办公改");

    let reloaded = PresetStore::load(path.clone());
    assert_eq!(reloaded.presets(), store.presets());
    assert_eq!(reloaded.presets().len(), 2);

    assert!(store.delete(&first.preset_id)?);
    assert!(!store.delete(&first.preset_id)?);
    let third = store.save(empty_input(PresetLayout::Two, "新预设"))?;
    assert_eq!(third.preset_id.as_str(), "p-00");

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：保存校验槽位数量、插件唯一与名称非空。
#[test]
fn rejects_invalid_preset_inputs() -> anyhow::Result<()> {
    let root = create_temp_root("preset-validate")?;
    let mut store = PresetStore::load(root.join("presets.json"));

    let wrong_slots = PresetInput {
        preset_id: None,
        name: "bad".to_string(),
        mode: PluginMode::Dock,
        layout: PresetLayout::Four,
        panel_slots: vec![None; 2],
        solo_slots: Vec::new(),
    };
    let error = match store.save(wrong_slots) {
        Ok(_) => anyhow::bail!("invalid slot count should fail"),
        Err(error) => error,
    };
    assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));

    let mut duplicate = empty_input(PresetLayout::Two, "dup");
    duplicate.panel_slots[0] = Some(PluginId::parse("local.a")?);
    duplicate.solo_slots = vec![PluginId::parse("local.a")?];
    let error = match store.save(duplicate) {
        Ok(_) => anyhow::bail!("duplicate plugin should fail"),
        Err(error) => error,
    };
    assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));

    let empty_name = empty_input(PresetLayout::Two, "   ");
    assert!(store.save(empty_name).is_err());

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：损坏或单条无效的 presets.json 回退空数组与丢弃无效条目，槽位长度自动对齐。
#[test]
fn handles_corrupted_and_partial_presets_file() -> anyhow::Result<()> {
    let root = create_temp_root("preset-corrupt")?;
    let corrupted = root.join("corrupted.json");
    fs::write(&corrupted, "{bad")?;
    let store = PresetStore::load(corrupted);
    assert!(store.presets().is_empty());
    assert!(store.load_warning().is_some());

    let partial = root.join("partial.json");
    fs::write(
        &partial,
        r#"[
            {"preset_id":"p-00","name":"ok","layout":"three","panel_slots":[null],"solo_slots":["local.a","local.a"]},
            {"preset_id":"bad","name":"bad"},
            {"preset_id":"p-00","name":"dup"},
            {"preset_id":"p-01","name":"  "}
        ]"#,
    )?;
    let store = PresetStore::load(partial);
    assert_eq!(store.presets().len(), 1);
    let preset = &store.presets()[0];
    assert_eq!(preset.name, "ok");
    assert_eq!(preset.panel_slots.len(), 3);
    assert_eq!(preset.solo_slots.len(), 1);

    let _ = fs::remove_dir_all(&root);
    Ok(())
}
