use std::collections::HashSet;

use super::*;
use crate::contract::ErrorCode;
use crate::contract::ShortcutBinding;
use crate::contract::ShortcutScope;
use crate::test_support::create_temp_root;
use cogx_fs as fs;

// 组合键归一化：修饰键按固定顺序输出，别名折叠到规范名。
#[test]
fn normalizes_accelerator_modifiers_and_keys() {
    assert_eq!(normalize_accelerator("shift+mod+b").unwrap(), "Mod+Shift+B");
    assert_eq!(
        normalize_accelerator("ctrl+alt+space").unwrap(),
        "Ctrl+Alt+Space"
    );
    assert_eq!(
        normalize_accelerator("CommandOrControl+Tab").unwrap(),
        "Mod+Tab"
    );
    assert!(normalize_accelerator("Mod+UnknownKey").is_err());
    assert!(normalize_accelerator("Ctrl+Ctrl+A").is_err());
}

// 作用域校验：全局必须带修饰键，保留组合与非法键拒绝，应用内允许功能键；保留列表按平台区分。
#[test]
fn validates_accelerator_by_scope_and_reserved_list() {
    assert!(validate_accelerator("Ctrl+Alt+T", ShortcutScope::Global).is_ok());
    assert!(validate_accelerator("K", ShortcutScope::Global).is_err());
    assert!(
        validate_accelerator_for("Mod+Tab", ShortcutScope::Global, ShortcutPlatform::MacOs)
            .is_err()
    );
    assert!(
        validate_accelerator_for("Mod+Tab", ShortcutScope::Global, ShortcutPlatform::Other).is_ok()
    );
    assert!(
        validate_accelerator_for("Ctrl+Tab", ShortcutScope::Global, ShortcutPlatform::Other)
            .is_ok()
    );
    assert_eq!(
        validate_accelerator("F5", ShortcutScope::InApp).unwrap(),
        "F5"
    );
    assert!(validate_accelerator("K", ShortcutScope::InApp).is_err());
}

// 平台语义：非 macOS 上 Mod 与 Ctrl 是同一物理键，禁止同一组合键混写、同组重复绑定；
// macOS 上两者不同，可各自绑定；系统保留组合也按平台判定（Ctrl+Tab 默认键在非 macOS 可用）。
#[test]
fn folds_mod_and_ctrl_on_non_macos() {
    assert!(
        validate_accelerator_for("Mod+Ctrl+A", ShortcutScope::Global, ShortcutPlatform::MacOs)
            .is_ok()
    );
    assert_eq!(
        validate_accelerator_for("Mod+Ctrl+A", ShortcutScope::Global, ShortcutPlatform::Other)
            .unwrap_err()
            .code(),
        ErrorCode::ShortcutInvalid
    );

    let mod_row = ShortcutBinding {
        accelerator: "Mod+A".to_string(),
        events: vec!["host.control.open".to_string()],
        enabled: true,
    };
    let ctrl_row = ShortcutBinding {
        accelerator: "Ctrl+A".to_string(),
        events: vec!["host.control.open".to_string()],
        enabled: true,
    };
    let mut allowed: HashSet<String> = HashSet::new();
    allowed.insert("host.control.open".to_string());
    let rows = vec![mod_row.clone(), ctrl_row.clone()];
    assert_eq!(
        validate_bindings_for(
            ShortcutScope::Global,
            rows.clone(),
            &allowed,
            ShortcutPlatform::Other
        )
        .unwrap_err()
        .code(),
        ErrorCode::ShortcutDuplicate
    );
    assert!(
        validate_bindings_for(
            ShortcutScope::Global,
            rows,
            &allowed,
            ShortcutPlatform::MacOs
        )
        .is_ok()
    );

    // 非 macOS 保留组合 Ctrl+Alt+Delete 按 Mod+Alt+Delete 归一后命中；Ctrl+Tab 不命中。
    assert!(
        validate_accelerator_for(
            "Ctrl+Alt+Delete",
            ShortcutScope::Global,
            ShortcutPlatform::Other
        )
        .is_err()
    );
    assert!(
        validate_accelerator_for("Ctrl+Tab", ShortcutScope::InApp, ShortcutPlatform::Other).is_ok()
    );
    assert!(
        validate_accelerator_for("Ctrl+Tab", ShortcutScope::InApp, ShortcutPlatform::MacOs).is_ok()
    );
}

// 整组校验：拒绝重复组合键、空事件、未知事件与超过上限的事件数。
#[test]
fn rejects_duplicate_and_unknown_bindings() -> anyhow::Result<()> {
    let mut allowed: HashSet<String> = HashSet::new();
    allowed.insert("host.control.open".to_string());
    let duplicate = vec![
        ShortcutBinding {
            accelerator: "Ctrl+Alt+A".to_string(),
            events: vec!["host.control.open".to_string()],
            enabled: true,
        },
        ShortcutBinding {
            accelerator: "ctrl+alt+a".to_string(),
            events: vec!["host.control.open".to_string()],
            enabled: true,
        },
    ];
    assert!(validate_bindings(ShortcutScope::Global, duplicate, &allowed).is_err());
    let unknown = vec![ShortcutBinding {
        accelerator: "Ctrl+Alt+B".to_string(),
        events: vec!["host.unknown".to_string()],
        enabled: true,
    }];
    assert!(validate_bindings(ShortcutScope::Global, unknown, &allowed).is_err());
    let empty = vec![ShortcutBinding {
        accelerator: "Ctrl+Alt+C".to_string(),
        events: Vec::new(),
        enabled: true,
    }];
    assert!(validate_bindings(ShortcutScope::Global, empty, &allowed).is_err());
    Ok(())
}

// 校验：允许未绑定组合键的占位行（事件为空或有效），且多个未绑定行不触发重复校验。
#[test]
fn accepts_unbound_placeholder_rows() {
    let mut allowed: HashSet<String> = HashSet::new();
    allowed.insert("host.control.open".to_string());
    let rows = vec![
        ShortcutBinding {
            accelerator: String::new(),
            events: Vec::new(),
            enabled: true,
        },
        ShortcutBinding {
            accelerator: "  ".to_string(),
            events: vec!["host.control.open".to_string()],
            enabled: true,
        },
    ];
    match validate_bindings(ShortcutScope::Global, rows, &allowed) {
        Ok(normalized) => {
            assert_eq!(normalized.len(), 2);
            assert_eq!(normalized[0].accelerator, "");
            assert!(normalized[0].events.is_empty());
            assert_eq!(normalized[1].accelerator, "");
            assert_eq!(normalized[1].events, vec!["host.control.open".to_string()]);
        }
        Err(_) => panic!("unbound rows should be accepted"),
    }
}

// 存储：缺失时回退默认（全局为空、应用内带预置行），更新先落盘再换内存且重启后可读。
#[test]
fn store_round_trips_and_defaults() -> anyhow::Result<()> {
    let root = create_temp_root("shortcut-store")?;
    let path = root.join("shortcuts.json");
    let mut store = ShortcutStore::load(path.clone());
    assert!(store.global().is_empty());
    assert_eq!(store.in_app(), default_in_app_bindings());

    let mut allowed = static_event_ids(ShortcutScope::Global);
    allowed.insert("plugin:local.demo:toggle".to_string());
    store.update(
        Some(vec![ShortcutBinding {
            accelerator: "ctrl+alt+t".to_string(),
            events: vec![
                "host.control.open".to_string(),
                "plugin:local.demo:toggle".to_string(),
            ],
            enabled: true,
        }]),
        None,
        &allowed,
        &static_event_ids(ShortcutScope::InApp),
    )?;
    assert_eq!(store.global()[0].accelerator, "Ctrl+Alt+T");
    let reloaded = ShortcutStore::load(path.clone());
    assert_eq!(reloaded.global().len(), 1);
    assert_eq!(reloaded.global()[0].events.len(), 2);

    assert!(
        store
            .update(Some(Vec::new()), None, &allowed, &HashSet::new())
            .is_ok()
    );
    store.reset()?;
    assert!(store.global().is_empty());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 插件元数据解析：shortcuts 只保留合法条目，非法作用域/键名/重复 id 被忽略或降级。
#[test]
fn parses_plugin_shortcuts_meta() -> anyhow::Result<()> {
    use crate::contract::PluginName;
    use crate::contract::PluginShortcutScope;
    let name = PluginName::parse("demo")?;
    let html = r#"<html><head><script id="cogx-meta" type="application/json">
    { "shortcuts": [
        { "id": "toggle", "title": "开始 / 暂停", "scope": "global", "default": "ctrl+alt+t" },
        { "id": "reset", "scope": "plugin" },
        { "id": "toggle", "title": "重复" },
        { "id": "Bad Id", "title": "非法" },
        { "id": "badkey", "default": "Ctrl+NotAKey" }
    ] }
    </script></head></html>"#;
    let meta = crate::plugin::meta::parse_index_meta(&name, html.as_bytes());
    assert_eq!(meta.shortcuts.len(), 3);
    assert_eq!(meta.shortcuts[0].id, "toggle");
    assert_eq!(meta.shortcuts[0].scope, PluginShortcutScope::Global);
    assert_eq!(meta.shortcuts[0].default.as_deref(), Some("Ctrl+Alt+T"));
    assert_eq!(meta.shortcuts[1].scope, PluginShortcutScope::Plugin);
    assert!(meta.shortcuts[1].default.is_none());
    assert!(meta.shortcuts[2].default.is_none());
    Ok(())
}

// 插件事件标识：构造与解析互逆，缺前缀、缺插件标识或缺快捷键 id 时解析失败。
#[test]
fn builds_and_parses_plugin_event_ids() {
    let id = plugin_event_id("local.demo", "toggle");
    assert_eq!(id, "plugin:local.demo:toggle");
    assert_eq!(parse_plugin_event_id(&id), Some(("local.demo", "toggle")));
    assert_eq!(parse_plugin_event_id("host.control.open"), None);
    assert_eq!(parse_plugin_event_id("plugin:local.demo:"), None);
    assert_eq!(parse_plugin_event_id("plugin::toggle"), None);
}

// 边界：每组绑定行数与单行事件数达到上限时拒绝，超过 1 条即失败。
#[test]
fn enforces_binding_and_event_limits() {
    let mut allowed: HashSet<String> = HashSet::new();
    allowed.insert("host.control.open".to_string());

    // 36 个单字符键 × 2 组修饰键足够构造 64 条互不重复的合法绑定。
    let keys: Vec<String> = ('A'..='Z')
        .chain('0'..='9')
        .map(|ch| ch.to_string())
        .collect();
    let mut rows: Vec<ShortcutBinding> = Vec::new();
    for index in 0..=MAX_BINDINGS_PER_SCOPE {
        let prefix = if index < keys.len() {
            "Ctrl+Alt"
        } else {
            "Ctrl+Shift"
        };
        rows.push(ShortcutBinding {
            accelerator: format!("{prefix}+{}", keys[index % keys.len()]),
            events: vec!["host.control.open".to_string()],
            enabled: true,
        });
    }
    assert!(
        validate_bindings(
            ShortcutScope::Global,
            rows[..MAX_BINDINGS_PER_SCOPE].to_vec(),
            &allowed
        )
        .is_ok()
    );
    assert!(validate_bindings(ShortcutScope::Global, rows, &allowed).is_err());

    let too_many_events: Vec<String> = (0..=MAX_EVENTS_PER_BINDING)
        .map(|_| "host.control.open".to_string())
        .collect();
    let binding = vec![ShortcutBinding {
        accelerator: "Ctrl+Alt+T".to_string(),
        events: too_many_events,
        enabled: true,
    }];
    assert!(validate_bindings(ShortcutScope::Global, binding, &allowed).is_err());
}

// 错误码映射：不同校验失败返回各自错误码，界面按 code 查字典显示中文文案。
#[test]
fn validation_errors_map_to_specific_codes() {
    assert_eq!(
        validate_accelerator("Mod+NotAKey", ShortcutScope::Global)
            .unwrap_err()
            .code(),
        ErrorCode::ShortcutInvalid
    );
    assert_eq!(
        validate_accelerator("K", ShortcutScope::Global)
            .unwrap_err()
            .code(),
        ErrorCode::ShortcutModifierRequired
    );
    assert_eq!(
        validate_accelerator_for("Mod+Tab", ShortcutScope::Global, ShortcutPlatform::MacOs)
            .unwrap_err()
            .code(),
        ErrorCode::ShortcutReserved
    );
    let mut allowed: HashSet<String> = HashSet::new();
    allowed.insert("host.control.open".to_string());
    let duplicate = vec![
        ShortcutBinding {
            accelerator: "Ctrl+Alt+A".to_string(),
            events: vec!["host.control.open".to_string()],
            enabled: true,
        },
        ShortcutBinding {
            accelerator: "ctrl+alt+a".to_string(),
            events: vec!["host.control.open".to_string()],
            enabled: true,
        },
    ];
    assert_eq!(
        validate_bindings(ShortcutScope::Global, duplicate, &allowed)
            .unwrap_err()
            .code(),
        ErrorCode::ShortcutDuplicate
    );
    let unknown_event = vec![ShortcutBinding {
        accelerator: "Ctrl+Alt+B".to_string(),
        events: vec!["host.missing".to_string()],
        enabled: true,
    }];
    assert_eq!(
        validate_bindings(ShortcutScope::Global, unknown_event, &allowed)
            .unwrap_err()
            .code(),
        ErrorCode::ShortcutEventInvalid
    );
    let too_many_events: Vec<String> = (0..=MAX_EVENTS_PER_BINDING)
        .map(|_| "host.control.open".to_string())
        .collect();
    let limit = vec![ShortcutBinding {
        accelerator: "Ctrl+Alt+C".to_string(),
        events: too_many_events,
        enabled: true,
    }];
    assert_eq!(
        validate_bindings(ShortcutScope::Global, limit, &allowed)
            .unwrap_err()
            .code(),
        ErrorCode::ShortcutLimitExceeded
    );
}
