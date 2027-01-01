// 工作区插件添加清单的单元测试：覆盖加载降级、补丁写入、添加开关与落盘顺序。

use cogx_fs as fs;

use super::PluginPatch;
use super::PluginStore;
use crate::contract::ErrorCode;
use crate::contract::PluginEntry;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::error::CogxError;
use crate::test_support::create_temp_root;

// 固定测试插件名，生成 local.demo。
fn plugin_name(value: &str) -> anyhow::Result<PluginName> {
    PluginName::parse(value)
}

// 构造临时目录下的 plugins.json 路径。
fn store_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join(".cogx").join("plugins.json")
}

// 构造只带添加字段的补丁，供各测试复用。
fn added_patch(added: bool) -> PluginPatch {
    PluginPatch {
        added: Some(added),
        ..PluginPatch::default()
    }
}

// 覆盖：文件缺失、损坏与部分无效时按空清单或保留有效项处理，并给出警告。
#[test]
fn load_handles_missing_corrupt_and_partial_files() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-load")?;
    let missing = PluginStore::load(store_path(&root));
    assert!(missing.entries().is_empty());
    assert!(missing.load_warning().is_none());

    let corrupt_path = root.join("corrupt.json");
    fs::write(&corrupt_path, "{not json")?;
    let corrupt = PluginStore::load(corrupt_path);
    assert!(corrupt.entries().is_empty());
    assert!(corrupt.load_warning().is_some());

    let partial_path = root.join("partial.json");
    fs::write(
        &partial_path,
        r#"[{"source":"local","plugin_name":"demo"},{"source":"local"},{"source":"local","plugin_name":"demo","enabled":true}]"#,
    )?;
    let partial = PluginStore::load(partial_path);
    assert_eq!(partial.entries().len(), 1);
    assert_eq!(partial.entries()[0].plugin_name.as_str(), "demo");
    assert!(!partial.entries()[0].enabled);
    assert!(partial.load_warning().is_some());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：添加默认禁用、重复添加幂等，启用状态写盘后重新加载可恢复。
#[test]
fn favorite_and_enabled_state_persist_in_order() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-persist")?;
    let path = store_path(&root);
    let mut store = PluginStore::load(path.clone());
    let first = PluginId::parse("local.first")?;
    let second = PluginId::parse("local.second")?;

    store.apply_patch(&first, &added_patch(true))?;
    store.apply_patch(&second, &added_patch(true))?;
    store.apply_patch(&first, &added_patch(true))?;
    assert_eq!(store.entries().len(), 2);
    assert!(!store.entries()[0].enabled);
    assert_eq!(store.entries()[0].plugin_name.as_str(), "first");

    let enable = PluginPatch {
        enabled: Some(true),
        ..PluginPatch::default()
    };
    store.apply_patch(&second, &enable)?;
    let reloaded = PluginStore::load(path);
    assert_eq!(reloaded.entries().len(), 2);
    let first_enabled = match reloaded.entry(&first) {
        Some(item) => item.enabled,
        None => return Err(anyhow::anyhow!("first plugin missing after reload")),
    };
    assert!(!first_enabled);
    assert!(
        reloaded
            .entry(&first)
            .map(|item| item.added)
            .unwrap_or(false)
    );
    assert!(
        reloaded
            .entry(&second)
            .map(|item| item.enabled)
            .unwrap_or(false)
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：取消添加移除条目并持久化；未添加插件设置启用返回 NOT_FOUND。
#[test]
fn remove_favorite_and_enable_unknown_plugin() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-remove")?;
    let path = store_path(&root);
    let mut store = PluginStore::load(path.clone());
    let ghost = PluginId::parse("local.ghost")?;
    let ghost_cleared = store.apply_patch(&ghost, &added_patch(false))?;
    assert!(!ghost_cleared.changed);

    let plugin_id = PluginId::parse("local.demo")?;
    store.apply_patch(&plugin_id, &added_patch(true))?;
    let cleared = store.apply_patch(&plugin_id, &added_patch(false))?;
    assert!(cleared.added_cleared);
    assert!(store.entries().is_empty());
    assert!(PluginStore::load(path).entries().is_empty());

    let enable = PluginPatch {
        enabled: Some(true),
        ..PluginPatch::default()
    };
    let missing = store
        .apply_patch(&plugin_id, &enable)
        .expect_err("enable missing plugin");
    let code = missing.downcast_ref::<CogxError>().map(|item| item.code);
    assert_eq!(code, Some(ErrorCode::NotFound));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：内置插件默认启用，可直接禁用并落保留记录，添加与取消添加保留禁用状态。
#[test]
fn built_in_plugin_defaults_enabled_and_persists_overrides() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-built-in")?;
    let path = store_path(&root);
    let mut store = PluginStore::load(path.clone());
    let plugin_id = PluginId::parse("built-in.clock")?;
    let enable = PluginPatch {
        enabled: Some(true),
        ..PluginPatch::default()
    };
    let disable = PluginPatch {
        enabled: Some(false),
        ..PluginPatch::default()
    };

    // 未写记录时启用 no-op，不产生多余条目
    let noop = store.apply_patch(&plugin_id, &enable)?;
    assert!(!noop.changed);
    assert!(store.entries().is_empty());

    // 禁用写入 added=false、enabled=false 的覆盖记录
    store.apply_patch(&plugin_id, &disable)?;
    assert_eq!(store.entries().len(), 1);
    let disabled = store
        .entry(&plugin_id)
        .ok_or_else(|| anyhow::anyhow!("built-in disable entry missing"))?;
    assert!(!disabled.added);
    assert!(!disabled.enabled);

    // 添加内置插件保留禁用状态并置 added=true
    store.apply_patch(&plugin_id, &added_patch(true))?;
    let added = store
        .entry(&plugin_id)
        .ok_or_else(|| anyhow::anyhow!("built-in entry missing"))?;
    assert!(added.added);
    assert!(!added.enabled);

    // 取消添加但保持禁用时保留记录
    store.apply_patch(&plugin_id, &added_patch(false))?;
    let still_disabled = store
        .entry(&plugin_id)
        .ok_or_else(|| anyhow::anyhow!("disabled built-in record should remain"))?;
    assert!(!still_disabled.added);
    assert!(!still_disabled.enabled);

    // 重新启用后再次取消添加会清理记录，回到默认启用状态
    store.apply_patch(&plugin_id, &enable)?;
    store.apply_patch(&plugin_id, &added_patch(true))?;
    store.apply_patch(&plugin_id, &added_patch(false))?;
    assert!(PluginStore::load(path).entries().is_empty());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：自动重载开关按插件持久化，未添加插件被拒。
#[test]
fn sets_auto_reload_flag_and_persists() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-auto-reload")?;
    let path = store_path(&root);
    let mut store = PluginStore::load(path.clone());
    let plugin_id = PluginId::parse("local.demo")?;
    store.apply_patch(&plugin_id, &added_patch(true))?;
    let auto_reload = PluginPatch {
        auto_reload: Some(true),
        ..PluginPatch::default()
    };
    store.apply_patch(&plugin_id, &auto_reload)?;
    let reloaded = PluginStore::load(path);
    let entry = reloaded
        .entry(&plugin_id)
        .ok_or_else(|| anyhow::anyhow!("entry missing"))?;
    assert!(entry.auto_reload);
    let missing = store
        .apply_patch(&PluginId::parse("local.ghost")?, &auto_reload)
        .expect_err("missing plugin");
    let code = missing.downcast_ref::<CogxError>().map(|item| item.code);
    assert_eq!(code, Some(ErrorCode::NotFound));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：导航栏开关按插件落盘，缺失条目自动补齐且内置插件保持默认启用语义。
#[test]
fn sets_navbar_override_and_persists() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-navbar")?;
    let path = store_path(&root);
    let mut store = PluginStore::load(path.clone());
    let demo = PluginId::parse("local.demo")?;
    store.apply_patch(&demo, &added_patch(true))?;
    let demo_navbar = PluginPatch {
        navbar: Some(false),
        ..PluginPatch::default()
    };
    store.apply_patch(&demo, &demo_navbar)?;
    let after_override = PluginStore::load(path.clone());
    let demo_entry = after_override
        .entry(&demo)
        .ok_or_else(|| anyhow::anyhow!("demo entry missing"))?;
    assert_eq!(demo_entry.navbar, Some(false));
    assert!(demo_entry.added);
    assert!(!demo_entry.enabled);

    // 未添加普通插件：写入覆盖条目但保持未添加与未启用
    let plain = PluginId::parse("local.plain")?;
    let plain_navbar = PluginPatch {
        navbar: Some(true),
        ..PluginPatch::default()
    };
    store.apply_patch(&plain, &plain_navbar)?;
    let plain_entry = store
        .entry(&plain)
        .ok_or_else(|| anyhow::anyhow!("plain entry missing"))?;
    assert_eq!(plain_entry.navbar, Some(true));
    assert!(!plain_entry.added);
    assert!(!plain_entry.enabled);

    // 内置插件：新建覆盖条目保持默认启用，不因只切导航栏被禁用
    let built_in = PluginId::parse("built-in.clock")?;
    let built_in_navbar = PluginPatch {
        navbar: Some(false),
        ..PluginPatch::default()
    };
    store.apply_patch(&built_in, &built_in_navbar)?;
    let reloaded = PluginStore::load(path);
    let built_in_entry = reloaded
        .entry(&built_in)
        .ok_or_else(|| anyhow::anyhow!("built-in entry missing"))?;
    assert_eq!(built_in_entry.navbar, Some(false));
    assert!(!built_in_entry.added);
    assert!(built_in_entry.enabled);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：落盘失败时内存记录保持不变，修复磁盘后可继续持久化。
#[test]
fn failed_persist_keeps_memory_unchanged() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-failure")?;
    let path = store_path(&root);
    fs::create_dir_all(&path)?;
    let mut store = PluginStore::load(path.clone());
    let result = store.add_to_workspace(SourceId::local(), plugin_name("demo")?);
    assert!(result.is_err());
    assert!(store.entries().is_empty());

    fs::remove_dir_all(&path)?;
    store.add_to_workspace(SourceId::local(), plugin_name("demo")?)?;
    assert_eq!(store.entries().len(), 1);
    let raw = fs::read_to_string(&path)?;
    let parsed: Vec<PluginEntry> = serde_json::from_str(&raw)?;
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].plugin_name.as_str(), "demo");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：多字段补丁一次写盘生效，取消添加会标记 cleared；未添加的普通插件启用校验失败且不写盘。
#[test]
fn apply_patch_updates_multiple_fields_in_one_write() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-patch")?;
    let path = store_path(&root);
    let mut store = PluginStore::load(path.clone());
    let plugin_id = PluginId::parse("local.demo")?;
    let patch = PluginPatch {
        added: Some(true),
        enabled: Some(true),
        auto_reload: Some(true),
        navbar: Some(true),
        default_mode: Some(Some(PluginMode::Solo)),
    };
    let outcome = store.apply_patch(&plugin_id, &patch)?;
    assert!(outcome.changed);
    assert!(!outcome.added_cleared);
    assert!(!outcome.disabled);

    let reloaded = PluginStore::load(path);
    let entry = reloaded
        .entry(&plugin_id)
        .ok_or_else(|| anyhow::anyhow!("patched entry missing"))?;
    assert!(entry.added);
    assert!(entry.enabled);
    assert!(entry.auto_reload);
    assert_eq!(entry.navbar, Some(true));
    assert_eq!(entry.default_mode, Some(PluginMode::Solo));

    let clear = PluginPatch {
        added: Some(false),
        ..PluginPatch::default()
    };
    let cleared = store.apply_patch(&plugin_id, &clear)?;
    assert!(cleared.added_cleared);
    assert!(store.entries().is_empty());

    let invalid_id = PluginId::parse("local.ghost")?;
    let invalid = PluginPatch {
        enabled: Some(false),
        ..PluginPatch::default()
    };
    let error = match store.apply_patch(&invalid_id, &invalid) {
        Ok(_) => return Err(anyhow::anyhow!("expected added check to fail")),
        Err(error) => error,
    };
    assert!(error.to_string().contains("plugin is not added"));
    assert!(store.entries().is_empty());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：多字段补丁中后字段校验失败时，前面字段的改动既不写盘也不改内存。
#[test]
fn failed_patch_does_not_persist_earlier_changes() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-patch-rollback")?;
    let path = store_path(&root);
    let mut store = PluginStore::load(path.clone());
    let plugin_id = PluginId::parse("local.demo")?;
    store.apply_patch(&plugin_id, &added_patch(true))?;
    let patch = PluginPatch {
        added: Some(false),
        auto_reload: Some(true),
        ..PluginPatch::default()
    };
    let result = store.apply_patch(&plugin_id, &patch);
    assert!(result.is_err());
    let entry = store
        .entry(&plugin_id)
        .ok_or_else(|| anyhow::anyhow!("entry missing after failed patch"))?;
    assert!(entry.added);
    assert!(!entry.auto_reload);
    let reloaded = PluginStore::load(path);
    let persisted = reloaded
        .entry(&plugin_id)
        .ok_or_else(|| anyhow::anyhow!("persisted entry missing"))?;
    assert!(persisted.added);
    assert!(!persisted.auto_reload);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：恢复旧版误标为未添加的挂载源记录，本地与内置记录保持不变，重复调用不再写盘。
#[test]
fn restore_downgraded_mount_added_only_restores_mount_records() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-restore-mount")?;
    let path = store_path(&root);
    fs::create_dir_all(
        path.parent()
            .ok_or_else(|| anyhow::anyhow!("parent missing"))?,
    )?;
    fs::write(
        &path,
        r#"[
            {"source":"mount-00000000000000000000000000000001","plugin_name":"alpha","added":false,"enabled":true,"auto_reload":true},
            {"source":"mount-00000000000000000000000000000001","plugin_name":"beta","added":true,"enabled":true},
            {"source":"local","plugin_name":"ghost","added":false,"enabled":true},
            {"source":"local","plugin_name":"demo","added":true,"enabled":true},
            {"source":"built-in","plugin_name":"clock","added":false,"enabled":false}
        ]"#,
    )?;
    let mut store = PluginStore::load(path.clone());
    let mount_alpha = PluginId::parse("mount-00000000000000000000000000000001.alpha")?;
    let mount_beta = PluginId::parse("mount-00000000000000000000000000000001.beta")?;
    let local_ghost = PluginId::parse("local.ghost")?;
    let local_demo = PluginId::parse("local.demo")?;
    let built_in = PluginId::parse("built-in.clock")?;

    assert_eq!(store.restore_downgraded_mount_added()?, 1);
    let alpha = store
        .entry(&mount_alpha)
        .ok_or_else(|| anyhow::anyhow!("mount alpha missing"))?;
    assert!(alpha.added);
    assert!(alpha.auto_reload);
    assert!(
        store
            .entry(&mount_beta)
            .map(|item| item.added)
            .unwrap_or(false)
    );
    assert!(
        !store
            .entry(&local_ghost)
            .map(|item| item.added)
            .unwrap_or(true)
    );
    assert!(
        store
            .entry(&local_demo)
            .map(|item| item.added)
            .unwrap_or(false)
    );
    assert!(
        !store
            .entry(&built_in)
            .map(|item| item.added)
            .unwrap_or(true)
    );

    let mut reloaded = PluginStore::load(path);
    assert!(
        reloaded
            .entry(&mount_alpha)
            .map(|item| item.added)
            .unwrap_or(false)
    );
    assert_eq!(reloaded.restore_downgraded_mount_added()?, 0);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：恢复旧版挂载源记录时写盘失败保持内存状态不变。
#[test]
fn restore_failed_persist_keeps_memory_unchanged() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-restore-failure")?;
    let path = store_path(&root);
    fs::create_dir_all(
        path.parent()
            .ok_or_else(|| anyhow::anyhow!("parent missing"))?,
    )?;
    fs::write(
        &path,
        r#"[{"source":"mount-00000000000000000000000000000001","plugin_name":"alpha","added":false,"enabled":true}]"#,
    )?;
    let mut store = PluginStore::load(path.clone());
    let mount_alpha = PluginId::parse("mount-00000000000000000000000000000001.alpha")?;
    fs::remove_file(&path)?;
    fs::create_dir_all(&path)?;
    let result = store.restore_downgraded_mount_added();
    assert!(result.is_err());
    assert!(
        !store
            .entry(&mount_alpha)
            .map(|item| item.added)
            .unwrap_or(true)
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
