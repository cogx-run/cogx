// 挂载源登记、扫描、重扫与移除的单元测试。

use super::MountSourceRegistry;
use super::mount_source_id_for;
use crate::test_support::canonical_text;
use crate::test_support::create_temp_root;
use cogx_fs as fs;

// 在目录里写入一个最小插件（index.html）。
fn write_plugin(root: &std::path::Path, relative: &str, title: &str) -> anyhow::Result<()> {
    let directory = root.join(relative);
    fs::create_dir_all(&directory)?;
    let html = format!(
        "<!DOCTYPE html><html><head><title>{title}</title><script id=\"cogx-meta\" type=\"application/json\">{}</script></head><body></body></html>",
        serde_json::json!({ "title": title, "version": "1.2.3", "description": "desc" })
    );
    fs::write(directory.join("index.html"), html)?;
    Ok(())
}

// 覆盖：登记挂载源扫描 0–1 级、忽略不合规与过深目录，重复登记幂等，重扫可见新插件。
#[test]
fn registers_scans_and_rescans_mount_source() -> anyhow::Result<()> {
    let root = create_temp_root("mount-source")?;
    let sources_root = root.join("sources");
    let mount_dir = root.join("my-mount");
    write_plugin(&mount_dir, "alpha", "Alpha")?;
    write_plugin(&mount_dir, "Bad_Name", "Ignored")?;
    write_plugin(&mount_dir, "group/beta", "TooDeep")?;
    fs::create_dir_all(mount_dir.join("plain"))?;
    fs::write(mount_dir.join("plain/readme.txt"), b"text")?;

    let registry = MountSourceRegistry::load(sources_root.clone());
    assert!(registry.load_warning().is_none());
    let view = registry.register(&mount_dir, 100)?;
    assert!(view.source_id.as_str().starts_with("mount-"));
    assert_eq!(view.source_id.as_str().len(), 38);
    assert_eq!(view.title, "my-mount");
    assert!(view.available);
    assert_eq!(view.path, canonical_text(&mount_dir)?);
    assert_eq!(view.plugins.len(), 1);
    assert_eq!(view.plugins[0].plugin_name.as_str(), "alpha");
    assert_eq!(view.plugins[0].title, "Alpha");
    assert_eq!(view.plugins[0].version, "1.2.3");
    assert_eq!(view.created_at, 100);
    assert_eq!(view.updated_at, 100);
    // 登记文件落在全局 sources/ 下；目录内只新增来源清单，不改动插件文件
    let record_path = sources_root.join(format!("{}.json", view.source_id.as_str()));
    assert!(record_path.is_file());
    let manifest_path = mount_dir.join(".cogx-source.json");
    assert!(manifest_path.is_file());
    let manifest: serde_json::Value = serde_json::from_str(&fs::read_to_string(&manifest_path)?)?;
    assert_eq!(manifest["id"], view.source_id.as_str());
    assert!(!mount_dir.join("Bad_Name/README.md").exists());
    assert!(mount_dir.join("Bad_Name/index.html").is_file());

    // 清单随目录拷贝后标识保持不变，不依赖所在路径
    let copied = root.join("my-mount-copy");
    fs::create_dir_all(&copied)?;
    fs::copy(&manifest_path, copied.join(".cogx-source.json"))?;
    assert_eq!(mount_source_id_for(&copied)?, view.source_id);

    // 重复登记同一路径保持同一来源标识与创建时间，只刷新扫描结果
    let again = registry.register(&mount_dir, 200)?;
    assert_eq!(again.source_id, view.source_id);
    assert_eq!(again.created_at, 100);
    assert_eq!(again.updated_at, 200);

    // 新增插件后重扫可见
    write_plugin(&mount_dir, "gamma", "Gamma")?;
    let rescanned = registry.rescan(&view.source_id, 300)?;
    assert_eq!(rescanned.plugins.len(), 2);
    assert_eq!(rescanned.plugins[0].plugin_name.as_str(), "alpha");
    assert_eq!(rescanned.plugins[1].plugin_name.as_str(), "gamma");
    assert_eq!(rescanned.updated_at, 300);

    // 内存列表与扫描目录入口一致
    let list = registry.list();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].source_id, view.source_id);
    let entries = registry.scan_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].0, view.source_id);

    // 重新加载登记表仍可读回；改名只更新 title 并持久化，不影响来源标识与扫描时间
    let renamed = registry.rename(&view.source_id, "  我的挂载源  ")?;
    assert_eq!(renamed.title, "我的挂载源");
    assert_eq!(renamed.updated_at, 300);
    assert!(registry.rename(&view.source_id, "   ").is_err());
    let reloaded = MountSourceRegistry::load(sources_root.clone());
    let reloaded_list = reloaded.list();
    assert_eq!(reloaded_list.len(), 1);
    assert_eq!(reloaded_list[0].title, "我的挂载源");
    assert_eq!(reloaded_list[0].plugins.len(), 2);

    // 移除只删登记文件，挂载目录里的文件不动
    assert!(registry.remove(&view.source_id)?);
    assert!(!record_path.exists());
    assert!(registry.list().is_empty());
    assert!(!registry.remove(&view.source_id)?);
    assert!(mount_dir.join("alpha/index.html").is_file());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：挂载源首次登记使用自定义名称，重复登记忽略新名称；GitHub 安装根目录按来源标识隔离。
#[test]
fn register_with_title_keeps_first_title_and_prepares_github_install_root() -> anyhow::Result<()> {
    let root = create_temp_root("mount-source-title")?;
    let sources_root = root.join("sources");
    let mount_dir = root.join("titled-mount");
    write_plugin(&mount_dir, "alpha", "Alpha")?;
    let registry = MountSourceRegistry::load(sources_root);
    let first = registry.register_with_title(&mount_dir, Some("  我的挂载源  "), 100)?;
    assert_eq!(first.title, "我的挂载源");
    let again = registry.register_with_title(&mount_dir, Some("新名字"), 200)?;
    assert_eq!(again.title, "我的挂载源");
    let (_, github_source_id) = crate::identity::github_source_id_for_repo("mo7/plugins")?;
    let install_root = registry.github_plugin_install_root(&github_source_id)?;
    assert!(install_root.ends_with(github_source_id.as_str()));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：路径哈希确定性、目录不可用回退上次结果、损坏登记文件给警告、非法输入被拒。
#[test]
fn handles_hash_unavailable_and_corrupted_sources() -> anyhow::Result<()> {
    let root = create_temp_root("mount-source-edge")?;
    let sources_root = root.join("sources");
    let first = root.join("dir-a");
    let second = root.join("dir-b");
    fs::create_dir_all(&first)?;
    fs::create_dir_all(&second)?;
    let first_id = mount_source_id_for(&first)?;
    let second_id = mount_source_id_for(&second)?;
    assert_eq!(first_id, mount_source_id_for(&first)?);
    assert_ne!(first_id, second_id);
    assert!(first_id.is_mount());

    let registry = MountSourceRegistry::load(sources_root.clone());
    // 空目录也能登记，插件列表为空
    let view = registry.register(&first, 10)?;
    assert!(view.plugins.is_empty());
    // 目录被删后列表标 unavailable 并保留上次插件列表
    fs::remove_dir_all(&first)?;
    let list = registry.list();
    assert_eq!(list.len(), 1);
    assert!(!list[0].available);
    // 目录不可用时重扫报错
    assert!(registry.rescan(&view.source_id, 20).is_err());

    // 登记普通文件或不存在路径报错
    let file = root.join("plain.txt");
    fs::write(&file, b"x")?;
    assert!(registry.register(&file, 30).is_err());
    assert!(registry.register(&root.join("missing"), 30).is_err());

    // 损坏与非法命名文件加载时跳过并给出警告
    let corrupt_root = root.join("sources-corrupt");
    fs::create_dir_all(&corrupt_root)?;
    fs::write(
        corrupt_root.join("mount-ffffffffffffffffffffffffffffffff.json"),
        "{bad",
    )?;
    fs::write(corrupt_root.join("local.json"), "{}")?;
    let corrupted = MountSourceRegistry::load(corrupt_root);
    assert!(corrupted.load_warning().is_some());
    assert!(corrupted.list().is_empty());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：挂载源同时扫描主题与 UI 包，UI 目录不重复计入插件，改名持久化。
#[test]
fn scans_mount_themes_and_uis_without_double_counting_plugins() -> anyhow::Result<()> {
    let root = create_temp_root("mount-assets")?;
    let sources_root = root.join("sources");
    let mount_dir = root.join("bundle");
    write_plugin(&mount_dir, "alpha", "Alpha")?;

    let theme_dir = mount_dir.join("night-theme");
    fs::create_dir_all(&theme_dir)?;
    fs::write(
        theme_dir.join("meta.json"),
        r#"{"title":"Night","version":"1.0.0","description":"dark","ui":["*"],"style":{"common":["./common.css"]}}"#,
    )?;
    fs::write(theme_dir.join("common.css"), ":root{}")?;

    let ui_dir = mount_dir.join("origin-ui");
    fs::create_dir_all(&ui_dir)?;
    let ui_pages = [
        (
            "index.html",
            "<!DOCTYPE html><html><head><title>Origin UI</title><script id=\"cogx-meta\" type=\"application/json\">{\"title\":\"Origin UI\",\"version\":\"2.0.0\",\"description\":\"ui desc\"}</script></head><body></body></html>",
        ),
        (
            "workspace.html",
            "<!DOCTYPE html><html><body></body></html>",
        ),
        ("dock.html", "<!DOCTYPE html><html><body></body></html>"),
        ("presets.html", "<!DOCTYPE html><html><body></body></html>"),
        ("file.html", "<!DOCTYPE html><html><body></body></html>"),
        ("detail.html", "<!DOCTYPE html><html><body></body></html>"),
        ("dialog.html", "<!DOCTYPE html><html><body></body></html>"),
    ];
    for (name, content) in ui_pages {
        fs::write(ui_dir.join(name), content)?;
    }
    fs::create_dir_all(mount_dir.join("broken-ui"))?;
    fs::write(mount_dir.join("broken-ui/workspace.html"), b"<html></html>")?;

    let registry = MountSourceRegistry::load(sources_root);
    let view = registry.register(&mount_dir, 10)?;
    assert_eq!(view.title, "bundle");
    assert_eq!(view.plugins.len(), 1);
    assert_eq!(view.plugins[0].plugin_name.as_str(), "alpha");
    assert_eq!(view.themes.len(), 1);
    assert_eq!(view.themes[0].theme_name.as_str(), "night-theme");
    assert_eq!(view.themes[0].title, "Night");
    assert_eq!(view.uis.len(), 1);
    assert_eq!(view.uis[0].ui_name.as_str(), "origin-ui");
    assert_eq!(view.uis[0].title, "Origin UI");
    let listed = registry.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].themes.len(), 1);
    assert_eq!(listed[0].uis.len(), 1);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
