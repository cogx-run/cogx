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
    let (mut store, warning) = LauncherStore::load(path.clone());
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
    let (reloaded, warning) = LauncherStore::load(path.clone());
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

// 覆盖：扫描结果只经显式同步进入缓存，列表与查找叠加覆盖，隐藏后不再出现。
#[test]
fn launcher_store_merges_scanned_cache_and_hides_deleted() -> anyhow::Result<()> {
    let root = create_temp_root("launcher-scan")?;
    let path = root.join("launchers.json");
    let (mut store, warning) = LauncherStore::load(path);
    assert!(warning.is_none());
    assert_eq!(store.list().len(), 2);
    assert!(!store.has_scanned());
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
    assert!(store.find("scan.demo").is_some());
    assert!(store.delete("scan.demo")?);
    assert!(store.find("scan.demo").is_none());
    assert_eq!(store.list().len(), 2);
    let _ = cogx_fs::remove_dir_all(&root);
    Ok(())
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
