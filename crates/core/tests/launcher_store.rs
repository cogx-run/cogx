//! 启动器存储黑盒用例：只经公开接口验证内置项、扫描合并、隐藏与恢复、内置项不可删除。

use std::path::PathBuf;

use cogx_core::contract::{LauncherKind, LauncherSource, LauncherView};
use cogx_core::launcher::LauncherStore;

// 构造一条临时目录并返回 (根目录, 存储文件路径, 缓存目录)。
fn temp_paths(tag: &str) -> anyhow::Result<(PathBuf, PathBuf, PathBuf)> {
    let root = std::env::temp_dir().join(format!(
        "cogx-launcher-blackbox-{tag}-{}",
        std::process::id()
    ));
    if root.exists() {
        std::fs::remove_dir_all(&root)?;
    }
    std::fs::create_dir_all(&root)?;
    Ok((
        root.clone(),
        root.join("launchers.json"),
        root.join("cache"),
    ))
}

// 构造一条扫描到的程序启动器。
fn scanned(id: &str, name: &str, target: &str) -> LauncherView {
    LauncherView {
        launcher_id: id.to_string(),
        name: name.to_string(),
        icon: None,
        target: target.to_string(),
        args: String::new(),
        sources: vec![LauncherSource::Applications],
        kind: LauncherKind::App,
        open_directory: true,
        open_files: vec!["*".to_string()],
        publisher: None,
        version: None,
        install_dir: None,
    }
}

// 覆盖：空存储直接给出内置文件管理器与终端；扫描项可合并、隐藏、取消隐藏；内置项拒绝删除。
#[test]
fn builtin_launchers_survive_scan_and_hide_flow() -> anyhow::Result<()> {
    let (root, path, cache_dir) = temp_paths("flow")?;
    let (mut store, warning) = LauncherStore::load(path.clone(), cache_dir.clone());
    assert!(warning.is_none());

    let initial = store.list();
    let builtin_ids: Vec<String> = initial
        .iter()
        .filter(|item| item.sources.contains(&LauncherSource::Builtin))
        .map(|item| item.launcher_id.clone())
        .collect();
    assert_eq!(
        builtin_ids,
        vec!["explorer".to_string(), "terminal".to_string()]
    );
    for item in &initial {
        assert!(!item.name.is_empty());
    }

    let merged = store.sync_scanned(vec![scanned(
        "scan.demo",
        "演示应用",
        "/Applications/Demo.app",
    )]);
    assert!(merged.iter().any(|item| item.launcher_id == "scan.demo"));
    assert!(merged.iter().any(|item| item.launcher_id == "explorer"));

    // 隐藏扫描项后从 list 消失但仍可取消隐藏。
    assert!(store.delete("scan.demo")?);
    assert!(
        !store
            .list()
            .iter()
            .any(|item| item.launcher_id == "scan.demo")
    );
    assert!(
        store
            .hidden_list()
            .iter()
            .any(|item| item.launcher_id == "scan.demo")
    );
    assert!(store.unhide("scan.demo")?);
    assert!(
        store
            .list()
            .iter()
            .any(|item| item.launcher_id == "scan.demo")
    );

    // 内置项不可被删除或隐藏。
    assert!(store.delete("explorer").is_err());
    assert!(
        store
            .list()
            .iter()
            .any(|item| item.launcher_id == "explorer")
    );

    std::fs::remove_dir_all(&root)?;
    Ok(())
}
