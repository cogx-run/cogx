use super::DAY_MS;
use super::allocate_backup_directory;
use super::cleanup_backups;
use super::list_backups;
use super::restore_backup_source;
use super::snapshot_plugin_source;
use crate::test_support::create_temp_root;
use cogx_fs as fs;
use std::path::Path;

// 写入一个最小插件源码目录，供快照与回退测试使用。
fn write_plugin_source(directory: &Path, marker: &str) -> anyhow::Result<()> {
    fs::create_dir_all(directory.join("assets"))?;
    fs::write(directory.join("index.html"), marker)?;
    fs::write(directory.join("assets").join("data.txt"), marker)?;
    Ok(())
}

// 覆盖：首次分配使用时间戳与版本，目录已存在时按序追加后缀。
#[test]
fn allocates_unique_backup_directories() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-backup")?;
    let first = allocate_backup_directory(&root, 1000, "1.2.3");
    assert_eq!(first, root.join("1000_1.2.3"));
    cogx_fs::create_dir_all(&first)?;
    let second = allocate_backup_directory(&root, 1000, "1.2.3");
    assert_eq!(second, root.join("1000_1.2.3-1"));
    cogx_fs::create_dir_all(&second)?;
    assert_eq!(
        allocate_backup_directory(&root, 1000, "1.2.3"),
        root.join("1000_1.2.3-2")
    );
    let _ = cogx_fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：快照生成备份目录与索引，列表按时间倒序，回退能还原源码并拒绝非法名称。
#[test]
fn snapshots_lists_and_restores_plugin_source() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-backup-restore")?;
    let backup_root = root.join("backups").join("local.demo");
    let source = root.join("plugins").join("demo");
    write_plugin_source(&source, "v1")?;
    let first = snapshot_plugin_source(&backup_root, &source, 1000, "1.0.0")?;
    assert_eq!(first.name, "1000_1.0.0");
    assert!(first.size_bytes > 0);
    let second = snapshot_plugin_source(&backup_root, &source, 2000, "1.1.0")?;
    assert_eq!(second.name, "2000_1.1.0");

    let backups = list_backups(&backup_root);
    assert_eq!(backups.len(), 2);
    assert_eq!(backups[0].name, "2000_1.1.0");
    assert_eq!(backups[0].version, "1.1.0");
    assert_eq!(backups[1].name, "1000_1.0.0");

    // 当前源码被改写后，回退到旧快照应恢复旧内容
    fs::write(source.join("index.html"), "broken")?;
    restore_backup_source(&backup_root, "1000_1.0.0", &source)?;
    assert_eq!(fs::read_to_string(source.join("index.html"))?, "v1");
    assert_eq!(
        fs::read_to_string(source.join("assets").join("data.txt"))?,
        "v1"
    );
    assert!(restore_backup_source(&backup_root, "../escape", &source).is_err());
    assert!(restore_backup_source(&backup_root, "missing", &source).is_err());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：索引缺失时按目录名扫描兜底，非法目录名被忽略。
#[test]
fn lists_backups_by_scanning_when_index_missing() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-backup-scan")?;
    let backup_root = root.join("backups");
    fs::create_dir_all(backup_root.join("3000_2.0.0"))?;
    fs::write(backup_root.join("3000_2.0.0").join("index.html"), "v2")?;
    fs::create_dir_all(backup_root.join("not-a-backup"))?;

    let backups = list_backups(&backup_root);
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0].name, "3000_2.0.0");
    assert_eq!(backups[0].timestamp_ms, 3000);
    assert_eq!(backups[0].version, "2.0.0");
    assert!(backups[0].size_bytes > 0);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：按保留条数与天数清理旧快照并重写索引，非法参数被拒。
#[test]
fn cleans_backups_by_keep_count_and_days() -> anyhow::Result<()> {
    let root = create_temp_root("plugin-backup-cleanup")?;
    let backup_root = root.join("backups").join("local.demo");
    let source = root.join("plugins").join("demo");
    write_plugin_source(&source, "v1")?;
    let now = 10 * DAY_MS;
    snapshot_plugin_source(&backup_root, &source, now - 5 * DAY_MS, "1.0.0")?;
    snapshot_plugin_source(&backup_root, &source, now - 3 * DAY_MS, "1.1.0")?;
    snapshot_plugin_source(&backup_root, &source, now - DAY_MS, "1.2.0")?;

    assert!(cleanup_backups(&backup_root, None, None, now).is_err());
    assert!(cleanup_backups(&backup_root, Some(0), None, now).is_err());
    assert!(cleanup_backups(&backup_root, None, Some(0), now).is_err());

    let kept = cleanup_backups(&backup_root, Some(2), None, now)?;
    assert_eq!(kept.deleted_backups, 1);
    assert!(kept.freed_bytes > 0);
    let remaining = list_backups(&backup_root);
    assert_eq!(remaining.len(), 2);
    assert_eq!(remaining[0].version, "1.2.0");
    assert_eq!(remaining[1].version, "1.1.0");

    let expired = cleanup_backups(&backup_root, None, Some(2), now)?;
    assert_eq!(expired.deleted_backups, 1);
    let remaining = list_backups(&backup_root);
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].version, "1.2.0");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
