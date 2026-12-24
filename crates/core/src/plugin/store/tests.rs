// 工作区插件收藏清单的单元测试：覆盖加载降级、收藏开关与落盘顺序。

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

// 覆盖：收藏默认禁用、重复收藏幂等，启用状态写盘后重新加载可恢复。
#[test]
fn favorite_and_enabled_state_persist_in_order() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-persist")?;
    let path = store_path(&root);
    let mut store = PluginStore::load(path.clone());
    let first = PluginId::parse("local.first")?;
    let second = PluginId::parse("local.second")?;

    store.add_favorite(SourceId::local(), plugin_name("first")?)?;
    store.add_favorite(SourceId::local(), plugin_name("second")?)?;
    store.add_favorite(SourceId::local(), plugin_name("first")?)?;
    assert_eq!(store.entries().len(), 2);
    assert!(!store.entries()[0].enabled);
    assert_eq!(store.entries()[0].plugin_name.as_str(), "first");

    store.set_enabled(&second, true)?;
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
            .map(|item| item.favorited)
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

// 覆盖：取消收藏移除条目并持久化；未收藏插件设置启用返回 NOT_FOUND。
#[test]
fn remove_favorite_and_enable_unknown_plugin() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-remove")?;
    let path = store_path(&root);
    let mut store = PluginStore::load(path.clone());
    let plugin_id = PluginId::parse("local.demo")?;
    store.add_favorite(SourceId::local(), plugin_name("demo")?)?;

    assert!(!store.remove_favorite(&PluginId::parse("local.ghost")?)?);
    assert!(store.remove_favorite(&plugin_id)?);
    assert!(store.entries().is_empty());
    assert!(PluginStore::load(path).entries().is_empty());

    let missing = store
        .set_enabled(&plugin_id, true)
        .expect_err("enable missing plugin");
    let code = missing.downcast_ref::<CogxError>().map(|item| item.code);
    assert_eq!(code, Some(ErrorCode::NotFound));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：内置插件默认启用，可直接禁用并落保留记录，收藏与取消收藏保留禁用状态。
#[test]
fn built_in_plugin_defaults_enabled_and_persists_overrides() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-built-in")?;
    let path = store_path(&root);
    let mut store = PluginStore::load(path.clone());
    let plugin_id = PluginId::parse("built-in.clock")?;

    // 未写记录时启用 no-op，不产生多余条目
    store.set_enabled(&plugin_id, true)?;
    assert!(store.entries().is_empty());

    // 禁用写入 favorited=false、enabled=false 的覆盖记录
    store.set_enabled(&plugin_id, false)?;
    assert_eq!(store.entries().len(), 1);
    let disabled = store
        .entry(&plugin_id)
        .ok_or_else(|| anyhow::anyhow!("built-in disable entry missing"))?;
    assert!(!disabled.favorited);
    assert!(!disabled.enabled);

    // 收藏内置插件保留禁用状态并置 favorited=true
    store.add_favorite(SourceId::built_in(), plugin_name("clock")?)?;
    let favorited = store
        .entry(&plugin_id)
        .ok_or_else(|| anyhow::anyhow!("built-in entry missing"))?;
    assert!(favorited.favorited);
    assert!(!favorited.enabled);

    // 取消收藏但保持禁用时保留记录
    assert!(store.remove_favorite(&plugin_id)?);
    let still_disabled = store
        .entry(&plugin_id)
        .ok_or_else(|| anyhow::anyhow!("disabled built-in record should remain"))?;
    assert!(!still_disabled.favorited);
    assert!(!still_disabled.enabled);

    // 重新启用后再次取消收藏会清理记录，回到默认启用状态
    store.set_enabled(&plugin_id, true)?;
    store.add_favorite(SourceId::built_in(), plugin_name("clock")?)?;
    assert!(store.remove_favorite(&plugin_id)?);
    assert!(PluginStore::load(path).entries().is_empty());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：自动重载开关按插件持久化，未收藏插件被拒。
#[test]
fn sets_auto_reload_flag_and_persists() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-auto-reload")?;
    let path = store_path(&root);
    let mut store = PluginStore::load(path.clone());
    let plugin_id = PluginId::parse("local.demo")?;
    store.add_favorite(SourceId::local(), plugin_name("demo")?)?;
    store.set_auto_reload(&plugin_id, true)?;
    let reloaded = PluginStore::load(path);
    let entry = reloaded
        .entry(&plugin_id)
        .ok_or_else(|| anyhow::anyhow!("entry missing"))?;
    assert!(entry.auto_reload);
    let missing = store
        .set_auto_reload(&PluginId::parse("local.ghost")?, true)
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
    store.add_favorite(SourceId::local(), plugin_name("demo")?)?;
    store.set_navbar(&demo, false)?;
    let after_override = PluginStore::load(path.clone());
    let demo_entry = after_override
        .entry(&demo)
        .ok_or_else(|| anyhow::anyhow!("demo entry missing"))?;
    assert_eq!(demo_entry.navbar, Some(false));
    assert!(demo_entry.favorited);
    assert!(!demo_entry.enabled);

    // 未收藏普通插件：写入覆盖条目但保持未收藏与未启用
    let plain = PluginId::parse("local.plain")?;
    store.set_navbar(&plain, true)?;
    let plain_entry = store
        .entry(&plain)
        .ok_or_else(|| anyhow::anyhow!("plain entry missing"))?;
    assert_eq!(plain_entry.navbar, Some(true));
    assert!(!plain_entry.favorited);
    assert!(!plain_entry.enabled);

    // 内置插件：新建覆盖条目保持默认启用，不因只切导航栏被禁用
    let built_in = PluginId::parse("built-in.clock")?;
    store.set_navbar(&built_in, false)?;
    let reloaded = PluginStore::load(path);
    let built_in_entry = reloaded
        .entry(&built_in)
        .ok_or_else(|| anyhow::anyhow!("built-in entry missing"))?;
    assert_eq!(built_in_entry.navbar, Some(false));
    assert!(!built_in_entry.favorited);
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
    let result = store.add_favorite(SourceId::local(), plugin_name("demo")?);
    assert!(result.is_err());
    assert!(store.entries().is_empty());

    fs::remove_dir_all(&path)?;
    store.add_favorite(SourceId::local(), plugin_name("demo")?)?;
    assert_eq!(store.entries().len(), 1);
    let raw = fs::read_to_string(&path)?;
    let parsed: Vec<PluginEntry> = serde_json::from_str(&raw)?;
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].plugin_name.as_str(), "demo");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：多字段补丁一次写盘生效，取消收藏会标记 cleared；未收藏的普通插件启用校验失败且不写盘。
#[test]
fn apply_patch_updates_multiple_fields_in_one_write() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-store-patch")?;
    let path = store_path(&root);
    let mut store = PluginStore::load(path.clone());
    let plugin_id = PluginId::parse("local.demo")?;
    let patch = PluginPatch {
        favorited: Some(true),
        enabled: Some(true),
        auto_reload: Some(true),
        navbar: Some(true),
        open_with_workspace: Some(true),
        default_mode: Some(Some(PluginMode::Solo)),
    };
    let outcome = store.apply_patch(&plugin_id, &patch)?;
    assert!(outcome.changed);
    assert!(!outcome.favorited_cleared);
    assert!(!outcome.disabled);

    let reloaded = PluginStore::load(path);
    let entry = reloaded
        .entry(&plugin_id)
        .ok_or_else(|| anyhow::anyhow!("patched entry missing"))?;
    assert!(entry.favorited);
    assert!(entry.enabled);
    assert!(entry.auto_reload);
    assert_eq!(entry.navbar, Some(true));
    assert!(entry.open_with_workspace);
    assert_eq!(entry.default_mode, Some(PluginMode::Solo));

    let clear = PluginPatch {
        favorited: Some(false),
        ..PluginPatch::default()
    };
    let cleared = store.apply_patch(&plugin_id, &clear)?;
    assert!(cleared.favorited_cleared);
    assert!(store.entries().is_empty());

    let invalid_id = PluginId::parse("local.ghost")?;
    let invalid = PluginPatch {
        enabled: Some(false),
        ..PluginPatch::default()
    };
    let error = match store.apply_patch(&invalid_id, &invalid) {
        Ok(_) => return Err(anyhow::anyhow!("expected favorited check to fail")),
        Err(error) => error,
    };
    assert!(error.to_string().contains("plugin is not favorited"));
    assert!(store.entries().is_empty());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
