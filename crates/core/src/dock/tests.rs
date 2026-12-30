// 程序坞配置存储单元测试：覆盖默认值、排序项过滤去重、分类清洗与持久化。

use cogx_fs as fs;

use super::DockStore;
use crate::contract::DockCategory;
use crate::contract::DockConfig;
use crate::contract::DockEdge;
use crate::contract::DockItem;
use crate::contract::DockItemCategory;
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
                {"kind":"launcher","id":"scan.0123456789abcdef"},
                {"kind":"launcher","id":"bad id"},
                {"kind":"plugin","id":"local.demo"}
            ],
            "category_order": ["hidden", "plugin"],
            "collapsed": ["hidden", "preset"]
        }"#,
    )?;
    let store = DockStore::load(partial);
    assert!(store.config().detached);
    assert_eq!(store.config().edge, DockEdge::Left);
    assert!(store.config().transparent);
    assert!(!store.config().titlebar);
    assert_eq!(store.config().items.len(), 3);
    assert_eq!(store.config().items[0].id, "local.demo");
    assert_eq!(store.config().items[1].id, "p-00");
    assert_eq!(store.config().items[2].kind, DockItemKind::Launcher);
    // 旧配置缺少分类字段时补齐默认分类顺序，旧数据里的 hidden 分类标识被丢弃。
    assert_eq!(
        store.config().category_order,
        vec![
            "plugin".to_string(),
            "weblet".to_string(),
            "preset".to_string(),
            "launcher".to_string(),
        ]
    );
    assert_eq!(store.config().collapsed, vec!["preset".to_string()]);

    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：保存过滤无效项并落盘，重新加载保持内容，分类与归属清洗生效。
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
            item(DockItemKind::Launcher, "manual.0123456789abcdef"),
            item(DockItemKind::Preset, "p-01"),
        ],
        hidden: vec![
            item(DockItemKind::Plugin, "local.demo"),
            item(DockItemKind::Plugin, "bad"),
            item(DockItemKind::Plugin, "local.demo"),
        ],
        transparent: true,
        titlebar: false,
        categories: vec![
            DockCategory {
                category_id: "custom.work".to_string(),
                name: "  工作  ".to_string(),
            },
            DockCategory {
                category_id: "custom.work".to_string(),
                name: "重复标识".to_string(),
            },
            DockCategory {
                category_id: "custom.empty".to_string(),
                name: "   ".to_string(),
            },
            DockCategory {
                category_id: "plugin".to_string(),
                name: "占用默认标识".to_string(),
            },
            DockCategory {
                category_id: "custom.game".to_string(),
                name: "游戏".to_string(),
            },
        ],
        category_order: vec![
            "custom.game".to_string(),
            "plugin".to_string(),
            "custom.missing".to_string(),
            "custom.game".to_string(),
        ],
        assignments: vec![
            DockItemCategory {
                item: item(DockItemKind::Plugin, "local.demo"),
                category_id: "custom.game".to_string(),
            },
            DockItemCategory {
                item: item(DockItemKind::Plugin, "local.demo"),
                category_id: "custom.work".to_string(),
            },
            DockItemCategory {
                item: item(DockItemKind::Launcher, "manual.0123456789abcdef"),
                category_id: "custom.missing".to_string(),
            },
        ],
        collapsed: vec![
            "preset".to_string(),
            "custom.game".to_string(),
            "custom.missing".to_string(),
            "preset".to_string(),
        ],
    })?;
    assert_eq!(saved.items.len(), 3);
    assert_eq!(saved.hidden.len(), 1);
    assert_eq!(saved.hidden[0].id, "local.demo");
    assert!(saved.detached);
    assert!(saved.transparent);
    assert!(!saved.titlebar);
    assert_eq!(saved.categories.len(), 2);
    assert_eq!(saved.categories[0].name, "工作");
    assert_eq!(saved.categories[1].name, "游戏");
    assert_eq!(
        saved.category_order,
        vec![
            "custom.game".to_string(),
            "plugin".to_string(),
            "weblet".to_string(),
            "preset".to_string(),
            "launcher".to_string(),
            "custom.work".to_string(),
        ]
    );
    assert_eq!(saved.assignments.len(), 1);
    assert_eq!(saved.assignments[0].category_id, "custom.game");
    assert_eq!(
        saved.collapsed,
        vec!["preset".to_string(), "custom.game".to_string()]
    );
    let reloaded = DockStore::load(path);
    assert_eq!(reloaded.config(), &saved);
    assert_eq!(serde_json::to_string(&DockEdge::Bottom)?, "\"bottom\"");
    assert!(serde_json::from_str::<DockEdge>("\"middle\"").is_err());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
