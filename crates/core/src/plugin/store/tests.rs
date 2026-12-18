// 工作区插件收藏清单的单元测试：覆盖加载降级、收藏开关与落盘顺序。

use std::fs;

use super::PluginStore;
use crate::contract::ErrorCode;
use crate::contract::PluginEntry;
use crate::contract::PluginId;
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
