use super::LauncherOverride;
use super::LauncherStore;
use super::apply_override;
use super::builtin_launchers;
use super::infer_capabilities;
use super::merge_override;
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

// 覆盖：覆盖字段按传入项合并并应用到视图，空图标清空原有图标。
#[test]
fn merges_and_applies_launcher_override() {
    let mut target = LauncherOverride::default();
    merge_override(
        &mut target,
        LauncherOverride {
            name: Some("新名字".to_string()),
            open_files: Some(vec!["HTML".to_string()]),
            ..Default::default()
        },
    );
    merge_override(
        &mut target,
        LauncherOverride {
            icon: Some("  ".to_string()),
            ..Default::default()
        },
    );
    assert_eq!(target.name.as_deref(), Some("新名字"));
    assert_eq!(target.open_files, Some(vec![".html".to_string()]));
    let mut view = demo_launcher();
    apply_override(&mut view, &target);
    assert_eq!(view.name, "新名字");
    assert_eq!(view.open_files, vec![".html".to_string()]);
    assert!(view.icon.is_none());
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

// 覆盖：存储先写盘再改内存，添加/更新/删除与覆盖叠加生效。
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

    // 重新加载后覆盖仍生效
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
    let _ = cogx_fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：扫描结果写入磁盘缓存并可在重启后恢复，清理缓存后回到未扫描状态。
#[test]
fn launcher_store_persists_scan_cache_and_clears() -> anyhow::Result<()> {
    let root = create_temp_root("launcher-scan")?;
    let path = root.join("launchers.json");
    let cache_dir = root.join("cache").join("launchers");
    let (mut store, warning) = LauncherStore::load(path.clone(), cache_dir.clone());
    assert!(warning.is_none());
    assert_eq!(store.list().len(), 2);
    assert!(!store.has_scanned());
    assert!(store.scanned_at().is_none());
    let scanned = LauncherView {
        launcher_id: "scan.demo".to_string(),
        name: "扫描应用".to_string(),
        icon: None,
        target: "/tmp/scan-demo".to_string(),
        args: String::new(),
        source: LauncherSource::StartMenu,
        kind: LauncherKind::Exe,
        open_directory: false,
        open_files: Vec::new(),
        publisher: None,
        version: None,
        install_dir: None,
    };
    let merged = store.sync_scanned(vec![scanned]);
    assert_eq!(merged.len(), 3);
    assert!(store.has_scanned());
    assert!(store.scanned_at().is_some());
    assert!(cache_dir.join("launchers.json").exists());
    let summary = crate::launcher::launcher_cache_summary(&cache_dir);
    assert_eq!(summary.count, 1);
    assert!(summary.size_bytes > 0);
    assert!(summary.updated_at > 0);

    // 重启后直接从磁盘缓存恢复扫描结果
    let (reloaded, warning) = LauncherStore::load(path.clone(), cache_dir.clone());
    assert!(warning.is_none());
    assert!(reloaded.has_scanned());
    assert!(reloaded.find("scan.demo").is_some());
    assert_eq!(reloaded.list().len(), 3);

    // 隐藏扫描项后列表与查找都不再返回
    assert!(store.delete("scan.demo")?);
    assert!(store.find("scan.demo").is_none());
    assert_eq!(store.list().len(), 2);

    // 清理缓存：目录删除、内存清空、释放字节大于 0
    let freed = store.clear_scanned_cache();
    assert!(freed > 0);
    assert!(!store.has_scanned());
    assert!(!cache_dir.exists());
    let _ = cogx_fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：扫描项删除即隐藏并进入隐藏列表，取消隐藏后重新出现在列表与查找结果中。
#[test]
fn hides_and_unhides_scanned_launcher() -> anyhow::Result<()> {
    let root = create_temp_root("launcher-hide")?;
    let path = root.join("launchers.json");
    let cache_dir = root.join("cache").join("launchers");
    let (mut store, warning) = LauncherStore::load(path.clone(), cache_dir);
    assert!(warning.is_none());
    let scanned = LauncherView {
        launcher_id: "scan.demo".to_string(),
        name: "扫描应用".to_string(),
        icon: None,
        target: "/tmp/scan-demo".to_string(),
        args: String::new(),
        source: LauncherSource::StartMenu,
        kind: LauncherKind::Exe,
        open_directory: false,
        open_files: Vec::new(),
        publisher: None,
        version: None,
        install_dir: None,
    };
    store.sync_scanned(vec![scanned]);
    store.update(&LauncherUpdateParams {
        launcher_id: "scan.demo".to_string(),
        name: Some("改过的名字".to_string()),
        icon: None,
        args: Some("--flag".to_string()),
        open_directory: Some(true),
        open_files: Some(vec![".md".to_string()]),
    })?;
    assert!(store.delete("scan.demo")?);
    assert!(store.find("scan.demo").is_none());
    assert!(
        store
            .list()
            .iter()
            .all(|item| item.launcher_id != "scan.demo")
    );
    let hidden = store.hidden_list();
    assert_eq!(hidden.len(), 1);
    assert_eq!(hidden[0].launcher_id, "scan.demo");
    assert_eq!(hidden[0].name, "改过的名字");
    assert!(store.unhide("scan.demo")?);
    assert!(store.hidden_list().is_empty());
    let restored = store
        .find("scan.demo")
        .ok_or_else(|| anyhow::anyhow!("scan launcher missing after unhide"))?;
    // 隐藏与取消隐藏不丢失用户覆盖。
    assert_eq!(restored.name, "改过的名字");
    assert_eq!(restored.args, "--flag");
    assert!(restored.open_directory);
    assert_eq!(restored.open_files, vec![".md".to_string()]);
    assert!(!store.unhide("scan.demo")?);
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
