use super::LauncherStore;
use super::builtin_launchers;
use super::infer_capabilities;
use super::normalize_extensions;
use super::normalize_target_key;
use crate::contract::host_api::LauncherUpdateParams;
use crate::contract::{LauncherKind, LauncherSource, LauncherView};
use crate::test_support::create_temp_root;

// 覆盖：后缀规范化补点、去重，`*` 归为通配。
#[test]
fn normalizes_open_file_extensions() {
    assert_eq!(
        normalize_extensions(&["HTML".to_string(), ".md".to_string(), "html".to_string()]),
        vec![".html".to_string(), ".md".to_string()]
    );
    assert_eq!(
        normalize_extensions(&[".pdf".to_string(), "*".to_string()]),
        vec!["*".to_string()]
    );
    assert!(normalize_extensions(&[" ".to_string()]).is_empty());
}

// 覆盖：内置能力推断与路径比较键归一化。
#[test]
fn infers_capabilities_and_normalizes_keys() {
    let (directory, files) = infer_capabilities("Visual Studio Code", "code.exe");
    assert!(directory);
    assert_eq!(files, vec!["*".to_string()]);
    let (directory, files) = infer_capabilities("Google Chrome", "chrome.exe");
    assert!(!directory);
    assert_eq!(files, vec!["*".to_string()]);
    assert_eq!(builtin_launchers().len(), 2);
    assert_eq!(
        normalize_target_key("C:\\Program Files\\App\\"),
        "c:/program files/app"
    );
}

// 覆盖：手动添加项与更新直接写入 launchers.json，删除移除记录，内置项拒绝修改与删除。
#[test]
fn launcher_store_persists_add_update_delete() -> anyhow::Result<()> {
    let root = create_temp_root("launcher-store")?;
    let path = root.join("launchers.json");
    let cache_dir = root.join("cache").join("launchers");
    let (mut store, warning) = LauncherStore::load(path.clone(), cache_dir.clone());
    assert!(warning.is_none());
    assert_eq!(store.list().len(), 2);

    let added = store.add(demo_launcher())?;
    assert_eq!(added.launcher_id, "manual.demo");
    assert_eq!(store.list().len(), 3);
    let raw: serde_json::Value = serde_json::from_str(&cogx_fs::read_to_string(&path)?)?;
    assert_eq!(raw["custom"][0]["launcher_id"], "manual.demo");
    assert!(raw.get("overrides").is_none());

    let updated = store.update(&LauncherUpdateParams {
        launcher_id: "manual.demo".to_string(),
        name: Some("新名字".to_string()),
        icon: Some("  ".to_string()),
        args: Some("--flag {path}".to_string()),
        open_directory: Some(true),
        open_files: Some(vec!["HTML".to_string()]),
    })?;
    assert_eq!(updated.name, "新名字");
    assert!(updated.icon.is_none());
    assert!(updated.open_directory);
    assert_eq!(updated.open_files, vec![".html".to_string()]);
    let raw: serde_json::Value = serde_json::from_str(&cogx_fs::read_to_string(&path)?)?;
    assert_eq!(raw["custom"][0]["name"], "新名字");
    assert_eq!(raw["custom"][0]["args"], "--flag {path}");

    // 重新加载后修改仍生效
    let (reloaded, warning) = LauncherStore::load(path.clone(), cache_dir.clone());
    assert!(warning.is_none());
    let found = reloaded
        .find("manual.demo")
        .ok_or_else(|| anyhow::anyhow!("launcher missing after reload"))?;
    assert_eq!(found.name, "新名字");
    assert_eq!(found.args, "--flag {path}");

    assert!(store.delete("manual.demo")?);
    assert!(store.find("manual.demo").is_none());
    assert!(store.delete("explorer").is_err());
    assert!(
        store
            .update(&LauncherUpdateParams {
                launcher_id: "explorer".to_string(),
                name: Some("改名".to_string()),
                icon: None,
                args: None,
                open_directory: None,
                open_files: None,
            })
            .is_err()
    );
    let _ = cogx_fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：扫描结果落盘为完整记录（含用户修改与隐藏状态），重新扫描只做增删对比，清理缓存不影响程序列表。
#[test]
fn launcher_store_scan_diff_keeps_edits_and_hides() -> anyhow::Result<()> {
    let root = create_temp_root("launcher-scan")?;
    let path = root.join("launchers.json");
    let cache_dir = root.join("cache").join("launchers");
    let (mut store, warning) = LauncherStore::load(path.clone(), cache_dir.clone());
    assert!(warning.is_none());
    assert!(!store.has_scanned());
    assert!(store.scanned_at().is_none());

    let first = scanned_launcher("scan.a", "应用 A", "/tmp/a");
    let second = scanned_launcher("scan.b", "应用 B", "/tmp/b");
    let merged = store.sync_scanned(vec![first, second]);
    assert_eq!(merged.len(), 4);
    assert!(store.has_scanned());
    assert!(store.scanned_at().is_some());
    assert!(cache_dir.join("launchers.json").exists());
    let summary = crate::launcher::launcher_cache_summary(&cache_dir);
    assert_eq!(summary.count, 2);
    assert!(summary.size_bytes > 0);
    assert!(summary.updated_at > 0);

    // 扫描记录已复制进 launchers.json，修改直接写这份文件。
    store.update(&LauncherUpdateParams {
        launcher_id: "scan.a".to_string(),
        name: Some("改过的名字".to_string()),
        icon: None,
        args: Some("--flag".to_string()),
        open_directory: Some(true),
        open_files: Some(vec![".md".to_string()]),
    })?;
    let raw: serde_json::Value = serde_json::from_str(&cogx_fs::read_to_string(&path)?)?;
    assert_eq!(raw["scanned"][0]["name"], "改过的名字");
    assert!(raw.get("overrides").is_none());

    // 隐藏后进入隐藏列表，取消隐藏后恢复。
    assert!(store.delete("scan.b")?);
    assert!(store.find("scan.b").is_none());
    let hidden = store.hidden_list();
    assert_eq!(hidden.len(), 1);
    assert_eq!(hidden[0].launcher_id, "scan.b");
    assert!(store.unhide("scan.b")?);
    assert!(store.hidden_list().is_empty());
    assert!(!store.unhide("scan.b")?);

    // 重新扫描：scan.a 保留用户编辑，scan.b 从扫描中消失被移除，scan.c 新增。
    store.delete("scan.b")?;
    let fresh = vec![
        scanned_launcher("scan.a", "应用 A 原始", "/tmp/a"),
        scanned_launcher("scan.c", "应用 C", "/tmp/c"),
    ];
    let merged = store.sync_scanned(fresh);
    let ids: Vec<&str> = merged
        .iter()
        .map(|item| item.launcher_id.as_str())
        .collect();
    assert_eq!(ids, vec!["explorer", "terminal", "scan.a", "scan.c"]);
    let kept = store
        .find("scan.a")
        .ok_or_else(|| anyhow::anyhow!("scan.a missing"))?;
    assert_eq!(kept.name, "改过的名字");
    assert_eq!(kept.args, "--flag");
    assert!(kept.open_directory);
    assert_eq!(kept.open_files, vec![".md".to_string()]);
    assert!(store.find("scan.b").is_none());

    // 重启后直接从 launchers.json 恢复完整列表
    let (reloaded, warning) = LauncherStore::load(path.clone(), cache_dir.clone());
    assert!(warning.is_none());
    assert!(reloaded.has_scanned());
    assert_eq!(reloaded.list().len(), 4);
    assert!(reloaded.find("scan.a").is_some());

    // 清理缓存只删快照与图标，程序列表保持不变，仅回到未扫描状态。
    let freed = store.clear_scanned_cache();
    assert!(freed > 0);
    assert!(!store.has_scanned());
    assert!(!cache_dir.exists());
    assert_eq!(store.list().len(), 4);
    assert!(store.find("scan.a").is_some());
    let _ = cogx_fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：旧版 launchers.json（custom + overrides + hidden）加载时迁移为落盘扫描记录并应用旧覆盖与隐藏。
#[test]
fn launcher_store_migrates_legacy_format() -> anyhow::Result<()> {
    let root = create_temp_root("launcher-migrate")?;
    let path = root.join("launchers.json");
    let cache_dir = root.join("cache").join("launchers");
    cogx_fs::create_dir_all(&cache_dir)?;
    cogx_fs::write(
        &path,
        r#"{
            "custom": [{
                "launcher_id": "manual.demo",
                "name": "手动旧名",
                "icon": null,
                "target": "/tmp/demo",
                "args": "",
                "source": "manual",
                "kind": "exe",
                "open_directory": false,
                "open_files": [],
                "publisher": null,
                "version": null,
                "install_dir": null
            }],
            "overrides": {
                "manual.demo": { "name": "手动新名" },
                "scan.a": { "name": "扫描新名", "open_files": ["md"] }
            },
            "hidden": ["scan.b"]
        }"#,
    )?;
    let cache = serde_json::json!({
        "scanned_at": 1234,
        "items": [
            {
                "launcher_id": "scan.a",
                "name": "扫描旧名",
                "icon": null,
                "target": "/tmp/a",
                "args": "",
                "source": "start_menu",
                "kind": "exe",
                "open_directory": false,
                "open_files": [],
                "publisher": null,
                "version": null,
                "install_dir": null
            },
            {
                "launcher_id": "scan.b",
                "name": "扫描 B",
                "icon": null,
                "target": "/tmp/b",
                "args": "",
                "source": "start_menu",
                "kind": "exe",
                "open_directory": false,
                "open_files": [],
                "publisher": null,
                "version": null,
                "install_dir": null
            }
        ]
    });
    cogx_fs::write(
        cache_dir.join("launchers.json"),
        serde_json::to_string(&cache)?.as_bytes(),
    )?;

    let (store, warning) = LauncherStore::load(path.clone(), cache_dir);
    assert!(warning.is_none());
    assert!(store.has_scanned());
    assert_eq!(store.scanned_at(), Some(1234));
    let manual = store
        .find("manual.demo")
        .ok_or_else(|| anyhow::anyhow!("manual missing"))?;
    assert_eq!(manual.name, "手动新名");
    let scanned = store
        .find("scan.a")
        .ok_or_else(|| anyhow::anyhow!("scan.a missing"))?;
    assert_eq!(scanned.name, "扫描新名");
    assert_eq!(scanned.open_files, vec![".md".to_string()]);
    assert!(store.find("scan.b").is_none());
    let hidden = store.hidden_list();
    assert_eq!(hidden.len(), 1);
    assert_eq!(hidden[0].launcher_id, "scan.b");

    // 迁移结果已写回落盘文件，旧字段不再存在。
    let raw: serde_json::Value = serde_json::from_str(&cogx_fs::read_to_string(&path)?)?;
    assert!(raw.get("overrides").is_none());
    assert!(raw.get("hidden").is_none());
    assert_eq!(raw["scanned"].as_array().map(|items| items.len()), Some(2));
    let _ = cogx_fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：同一次扫描出现重复标识时只保留首条，不会写入重复记录。
#[test]
fn launcher_store_dedupes_same_scan_duplicates() -> anyhow::Result<()> {
    let root = create_temp_root("launcher-dedupe-scan")?;
    let path = root.join("launchers.json");
    let cache_dir = root.join("cache").join("launchers");
    let (mut store, warning) = LauncherStore::load(path.clone(), cache_dir.clone());
    assert!(warning.is_none());
    let registry = scanned_launcher("scan.dup", "注册表名称", "/tmp/game.exe");
    let steam = scanned_launcher("scan.dup", "Steam 名称", "d:/tmp/game.exe");
    let merged = store.sync_scanned(vec![registry, steam]);
    assert_eq!(merged.len(), 3);
    let found = store
        .find("scan.dup")
        .ok_or_else(|| anyhow::anyhow!("scan.dup missing"))?;
    assert_eq!(found.name, "注册表名称");
    let raw: serde_json::Value = serde_json::from_str(&cogx_fs::read_to_string(&path)?)?;
    assert_eq!(raw["scanned"].as_array().map(|items| items.len()), Some(1));
    let _ = cogx_fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：加载含重复标识的旧数据时自动去重，任意副本带隐藏标记则合并为隐藏。
#[test]
fn launcher_store_self_heals_duplicate_records() -> anyhow::Result<()> {
    let root = create_temp_root("launcher-dedupe-load")?;
    let path = root.join("launchers.json");
    let cache_dir = root.join("cache").join("launchers");
    cogx_fs::write(
        &path,
        r#"{
            "scanned": [
                {
                    "launcher_id": "scan.dup",
                    "name": "第一条",
                    "icon": null,
                    "target": "/tmp/game.exe",
                    "args": "",
                    "source": "registry",
                    "kind": "exe",
                    "open_directory": false,
                    "open_files": [],
                    "publisher": null,
                    "version": null,
                    "install_dir": null,
                    "hidden": true
                },
                {
                    "launcher_id": "scan.dup",
                    "name": "第二条",
                    "icon": null,
                    "target": "d:/tmp/game.exe",
                    "args": "",
                    "source": "steam",
                    "kind": "exe",
                    "open_directory": false,
                    "open_files": [],
                    "publisher": null,
                    "version": null,
                    "install_dir": null,
                    "hidden": false
                },
                {
                    "launcher_id": "scan.keep",
                    "name": "保留",
                    "icon": null,
                    "target": "/tmp/keep.exe",
                    "args": "",
                    "source": "start_menu",
                    "kind": "exe",
                    "open_directory": false,
                    "open_files": [],
                    "publisher": null,
                    "version": null,
                    "install_dir": null,
                    "hidden": false
                }
            ],
            "custom": []
        }"#,
    )?;
    let (store, warning) = LauncherStore::load(path.clone(), cache_dir);
    assert!(warning.is_none());
    assert!(store.find("scan.dup").is_none());
    let hidden = store.hidden_list();
    assert_eq!(hidden.len(), 1);
    assert_eq!(hidden[0].launcher_id, "scan.dup");
    assert_eq!(hidden[0].name, "第一条");
    assert!(store.find("scan.keep").is_some());
    let raw: serde_json::Value = serde_json::from_str(&cogx_fs::read_to_string(&path)?)?;
    assert_eq!(raw["scanned"].as_array().map(|items| items.len()), Some(2));
    let _ = cogx_fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：图标路由解析只接受合法标识的 PNG 路径。
#[test]
fn parses_launcher_icon_route() {
    assert_eq!(
        crate::launcher::launcher_icon_route("scan.0123456789abcdef"),
        "/__cogx_launcher_icon/scan.0123456789abcdef.png"
    );
    assert_eq!(
        crate::launcher::parse_launcher_icon_path("/__cogx_launcher_icon/scan.abc.png"),
        Some("scan.abc".to_string())
    );
    assert_eq!(
        crate::launcher::parse_launcher_icon_path("/__cogx_launcher_icon/../x.png"),
        None
    );
    assert_eq!(
        crate::launcher::parse_launcher_icon_path("/assets/app.js"),
        None
    );
}

// 测试用私有启动器记录。
fn demo_launcher() -> LauncherView {
    LauncherView {
        launcher_id: "manual.demo".to_string(),
        name: "旧名字".to_string(),
        icon: Some("/tmp/icon.png".to_string()),
        target: "/tmp/demo".to_string(),
        args: String::new(),
        source: LauncherSource::Manual,
        kind: LauncherKind::Exe,
        open_directory: false,
        open_files: Vec::new(),
        publisher: None,
        version: None,
        install_dir: None,
    }
}

// 测试用扫描启动器记录。
fn scanned_launcher(id: &str, name: &str, target: &str) -> LauncherView {
    LauncherView {
        launcher_id: id.to_string(),
        name: name.to_string(),
        icon: None,
        target: target.to_string(),
        args: String::new(),
        source: LauncherSource::StartMenu,
        kind: LauncherKind::Exe,
        open_directory: false,
        open_files: Vec::new(),
        publisher: None,
        version: None,
        install_dir: None,
    }
}
