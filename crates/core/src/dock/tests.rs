// 程序坞配置存储单元测试：覆盖默认值、排序项过滤去重与持久化。

use cogx_fs as fs;

use super::DockStore;
use crate::contract::DockConfig;
use crate::contract::DockEdge;
use crate::contract::DockItem;
use crate::contract::DockItemKind;
use crate::test_support::create_temp_root;

// 构造一条程序坞排序项。
fn item(kind: DockItemKind, id: &str) -> DockItem {
    DockItem {
        kind,
        id: id.to_string(),
    }
}

// 覆盖：缺失或损坏文件回到默认配置，加载时过滤非法标识与重复项。
#[test]
fn loads_default_and_sanitizes_items() -> anyhow::Result<()> {
    let root = create_temp_root("dock-store")?;
    let missing = root.join("missing.json");
    let store = DockStore::load(missing);
    assert_eq!(store.config(), &DockConfig::default());
    assert!(store.load_warning().is_none());

    let corrupted = root.join("corrupted.json");
    fs::write(&corrupted, "not json")?;
    let store = DockStore::load(corrupted);
    assert_eq!(store.config(), &DockConfig::default());
    assert!(store.load_warning().is_some());

    let partial = root.join("partial.json");
    fs::write(
        &partial,
        r#"{
            "detached": true,
            "items": [
                {"kind":"plugin","id":"local.demo"},
                {"kind":"plugin","id":"bad id"},
                {"kind":"preset","id":"p-00"},
                {"kind":"plugin","id":"local.demo"}
            ]
        }"#,
    )?;
    let store = DockStore::load(partial);
    assert!(store.config().detached);
    assert_eq!(store.config().edge, DockEdge::Left);
    assert!(store.config().transparent);
    assert!(!store.config().titlebar);
    assert_eq!(store.config().items.len(), 2);
    assert_eq!(store.config().items[0].id, "local.demo");
    assert_eq!(store.config().items[1].id, "p-00");

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：保存过滤无效项并落盘，重新加载保持内容，停靠边缘序列化为小写。
#[test]
fn saves_sanitized_config_and_round_trips() -> anyhow::Result<()> {
    let root = create_temp_root("dock-save")?;
    let path = root.join("dock.json");
    let mut store = DockStore::load(path.clone());
    let saved = store.save(DockConfig {
        detached: true,
        edge: DockEdge::Right,
        items: vec![
            item(DockItemKind::Preset, "p-01"),
            item(DockItemKind::Plugin, "local.demo"),
            item(DockItemKind::Plugin, "bad"),
            item(DockItemKind::Preset, "p-01"),
        ],
        hidden: vec![
            item(DockItemKind::Plugin, "local.demo"),
            item(DockItemKind::Plugin, "bad"),
            item(DockItemKind::Plugin, "local.demo"),
        ],
        transparent: true,
        titlebar: false,
    })?;
    assert_eq!(saved.items.len(), 2);
    assert_eq!(saved.hidden.len(), 1);
    assert_eq!(saved.hidden[0].id, "local.demo");
    assert!(saved.detached);
    assert!(saved.transparent);
    assert!(!saved.titlebar);
    let reloaded = DockStore::load(path);
    assert_eq!(reloaded.config(), &saved);
    assert_eq!(serde_json::to_string(&DockEdge::Bottom)?, "\"bottom\"");
    assert!(serde_json::from_str::<DockEdge>("\"middle\"").is_err());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
