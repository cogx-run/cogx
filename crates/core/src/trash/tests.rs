// 回收站单元测试：覆盖软删除、列表、复原、冲突保护、目录、彻底删除、清空与索引容错。

use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;

use super::TRASH_WARN_BYTES;
use super::TrashService;
use crate::contract::ErrorCode;
use crate::contract::TrashEntryView;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;

// 准备最小工作区目录并返回路径。
fn create_workspace(tag: &str) -> anyhow::Result<PathBuf> {
    let root = create_temp_root(tag)?;
    let workspace = root.join("workspace");
    fs::create_dir_all(workspace.join(".cogx").join("trash"))?;
    Ok(workspace)
}

// 在工作区根写入一个文件（自动建父目录）。
fn write_workspace_file(workspace: &Path, relative: &str, content: &[u8]) -> anyhow::Result<()> {
    let mut target = workspace.to_path_buf();
    for segment in relative.split('/') {
        target.push(segment);
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(target, content)?;
    Ok(())
}

// 覆盖：软删除生成索引与时间戳文件名，列表可见，复原回原路径且内容一致。
#[test]
fn soft_delete_and_restore_round_trips_file() -> anyhow::Result<()> {
    let workspace = create_workspace("trash-basic")?;
    write_workspace_file(&workspace, "notes/todo.md", b"hello")?;
    let service = TrashService::load(&workspace);
    let entry = service.soft_delete("notes/todo.md", 1_772_345_678_123)?;
    assert_eq!(entry.original_path, "notes/todo.md");
    assert_eq!(entry.trash_name, "1772345678-1_todo.md");
    assert_eq!(entry.deleted_at, 1_772_345_678_123);
    assert!(!entry.is_directory);
    assert_eq!(entry.size_bytes, 5);
    assert!(!workspace.join("notes").join("todo.md").exists());
    assert!(
        workspace
            .join(".cogx")
            .join("trash")
            .join("1772345678-1_todo.md")
            .is_file()
    );

    let listed = service.list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].trash_name, "1772345678-1_todo.md");
    assert_eq!(service.size_bytes(), 5);

    // 删掉原父目录后复原，原目录应自动重建
    fs::remove_dir_all(workspace.join("notes"))?;
    let restored = service.restore("1772345678-1_todo.md")?;
    assert_eq!(restored.original_path, "notes/todo.md");
    assert_eq!(fs::read(workspace.join("notes").join("todo.md"))?, b"hello");
    assert!(
        !workspace
            .join(".cogx")
            .join("trash")
            .join("1772345678-1_todo.md")
            .exists()
    );
    assert!(service.list().is_empty());
    assert_eq!(service.size_bytes(), 0);

    // 索引落盘后重载仍为空
    let reloaded = TrashService::load(&workspace);
    assert!(reloaded.list().is_empty());
    let _ = fs::remove_dir_all(workspace.parent().unwrap_or(&workspace));
    Ok(())
}

// 覆盖：同一秒删除同名文件序号递增；复原时原位置被占用不覆盖并提示改名。
#[test]
fn same_second_deletes_increment_sequence_and_restore_blocks_conflicts() -> anyhow::Result<()> {
    let workspace = create_workspace("trash-conflict")?;
    let service = TrashService::load(&workspace);
    write_workspace_file(&workspace, "a.txt", b"first")?;
    let first = service.soft_delete("a.txt", 1_772_345_678_000)?;
    assert_eq!(first.trash_name, "1772345678-1_a.txt");
    write_workspace_file(&workspace, "a.txt", b"second")?;
    let second = service.soft_delete("a.txt", 1_772_345_678_000)?;
    assert_eq!(second.trash_name, "1772345678-2_a.txt");

    // 原位置重新创建同名文件，复原必须报错且不覆盖
    write_workspace_file(&workspace, "a.txt", b"occupied")?;
    let result = service.restore("1772345678-1_a.txt");
    match result {
        Ok(_) => return Err(anyhow::anyhow!("restore should reject occupied target")),
        Err(error) => {
            assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));
            assert!(error.to_string().contains("already exists"));
        }
    }
    assert_eq!(fs::read(workspace.join("a.txt"))?, b"occupied");
    // 失败后条目仍在回收站
    assert_eq!(service.list().len(), 2);
    let _ = fs::remove_dir_all(workspace.parent().unwrap_or(&workspace));
    Ok(())
}

// 覆盖：目录整个作为一个条目软删除，体积递归统计，复原后目录树完整。
#[test]
fn soft_delete_and_restore_directory_tree() -> anyhow::Result<()> {
    let workspace = create_workspace("trash-dir")?;
    write_workspace_file(&workspace, "notes/a.txt", b"aaa")?;
    write_workspace_file(&workspace, "notes/sub/b.txt", b"bb")?;
    let service = TrashService::load(&workspace);
    let entry = service.soft_delete("notes", 1_772_345_678_000)?;
    assert!(entry.is_directory);
    assert_eq!(entry.trash_name, "1772345678-1_notes");
    assert_eq!(entry.size_bytes, 5);
    assert_eq!(service.size_bytes(), 5);
    assert!(!workspace.join("notes").exists());

    let restored = service.restore(&entry.trash_name)?;
    assert!(restored.is_directory);
    assert_eq!(fs::read(workspace.join("notes").join("a.txt"))?, b"aaa");
    assert_eq!(
        fs::read(workspace.join("notes").join("sub").join("b.txt"))?,
        b"bb"
    );
    assert!(service.list().is_empty());
    let _ = fs::remove_dir_all(workspace.parent().unwrap_or(&workspace));
    Ok(())
}

// 覆盖：彻底删除单条与清空全部；不存在的条目删除返回 false。
#[test]
fn purge_and_empty_remove_entries() -> anyhow::Result<()> {
    let workspace = create_workspace("trash-purge")?;
    write_workspace_file(&workspace, "one.txt", b"1")?;
    write_workspace_file(&workspace, "two.txt", b"2")?;
    let service = TrashService::load(&workspace);
    let first = service.soft_delete("one.txt", 1_772_345_678_000)?;
    let _second = service.soft_delete("two.txt", 1_772_345_678_000)?;
    assert!(service.purge(&first.trash_name)?);
    assert!(!service.purge(&first.trash_name)?);
    assert_eq!(service.list().len(), 1);
    assert!(
        !workspace
            .join(".cogx")
            .join("trash")
            .join(&first.trash_name)
            .exists()
    );

    let removed = service.empty()?;
    assert_eq!(removed, 1);
    assert!(service.list().is_empty());
    assert_eq!(service.size_bytes(), 0);
    let index = fs::read_to_string(workspace.join(".cogx").join("trash").join("index.json"))?;
    assert_eq!(index.trim(), "[]");
    let _ = fs::remove_dir_all(workspace.parent().unwrap_or(&workspace));
    Ok(())
}

// 覆盖：索引缺失或损坏按空列表处理并记录警告；缺失索引写入后恢复空数组。
#[test]
fn handles_missing_and_corrupted_index() -> anyhow::Result<()> {
    let workspace = create_workspace("trash-index")?;
    let missing = TrashService::load(&workspace);
    assert!(missing.list().is_empty());
    assert!(missing.load_warning().is_none());

    let broken = workspace.join(".cogx").join("trash").join("index.json");
    fs::write(&broken, "{not-json")?;
    let corrupted = TrashService::load(&workspace);
    assert!(corrupted.list().is_empty());
    assert!(corrupted.load_warning().is_some());

    // 写入新条目会覆盖损坏索引
    write_workspace_file(&workspace, "x.txt", b"x")?;
    let entry = corrupted.soft_delete("x.txt", 1000)?;
    assert_eq!(entry.trash_name, "1-1_x.txt");
    let reloaded = TrashService::load(&workspace);
    assert_eq!(reloaded.list().len(), 1);
    assert!(reloaded.load_warning().is_none());
    let _ = fs::remove_dir_all(workspace.parent().unwrap_or(&workspace));
    Ok(())
}

// 覆盖：软删除与复原都拒绝路径穿越、隐藏路径与符号链接。
#[test]
fn rejects_escape_hidden_paths_and_symlinks() -> anyhow::Result<()> {
    let workspace = create_workspace("trash-safety")?;
    let service = TrashService::load(&workspace);
    assert!(service.soft_delete("../outside.txt", 1000).is_err());
    assert!(service.soft_delete(".cogx/plugins.json", 1000).is_err());
    assert!(service.soft_delete("no-such-file", 1000).is_err());
    assert!(service.restore("../evil").is_err());
    assert!(service.restore("missing-entry").is_err());

    #[cfg(unix)]
    {
        let target = workspace.parent().unwrap_or(&workspace).join("real.txt");
        fs::write(&target, b"real")?;
        std::os::unix::fs::symlink(&target, workspace.join("link.txt"))?;
        assert!(service.soft_delete("link.txt", 1000).is_err());
    }

    // 篡改索引里的原路径为越界路径，复原必须拒绝
    let trash = workspace.join(".cogx").join("trash");
    fs::write(trash.join("1-1_evil.txt"), b"evil")?;
    fs::write(
        trash.join("index.json"),
        "[{\"trash_name\":\"1-1_evil.txt\",\"original_path\":\"../evil.txt\",\"deleted_at\":1000}]",
    )?;
    let tampered = TrashService::load(&workspace);
    let result = tampered.restore("1-1_evil.txt");
    assert!(result.is_err());
    assert!(trash.join("1-1_evil.txt").exists());
    let _ = fs::remove_dir_all(workspace.parent().unwrap_or(&workspace));
    Ok(())
}

// 覆盖：体积阈值常量保持为 100 MB；视图字段序列化符合契约。
#[test]
fn exposes_warn_threshold_and_view_fields() -> anyhow::Result<()> {
    assert_eq!(TRASH_WARN_BYTES, 100 * 1024 * 1024);
    let view = TrashEntryView {
        trash_name: "100-1_a.txt".to_string(),
        original_path: "a.txt".to_string(),
        deleted_at: 100,
        is_directory: false,
        size_bytes: 1,
    };
    let value = serde_json::to_value(&view)?;
    assert_eq!(value["trash_name"], "100-1_a.txt");
    assert_eq!(value["original_path"], "a.txt");
    assert_eq!(value["deleted_at"], 100);
    assert_eq!(value["is_directory"], false);
    assert_eq!(value["size_bytes"], 1);
    Ok(())
}

// 覆盖：手改索引写入越界 trash_name、非法 original_path 与重复项时加载丢弃并给警告。
#[test]
fn drops_tampered_index_records_on_load() -> anyhow::Result<()> {
    let workspace = create_workspace("trash-tamper")?;
    let trash = workspace.join(".cogx").join("trash");
    fs::write(trash.join("1-1_ok.txt"), b"ok")?;
    fs::write(
        trash.join("index.json"),
        r#"[
            {"trash_name":"1-1_ok.txt","original_path":"notes/ok.txt","deleted_at":1000},
            {"trash_name":"../evil.txt","original_path":"evil.txt","deleted_at":1000},
            {"trash_name":"1-2_evil.txt","original_path":"../evil.txt","deleted_at":1000},
            {"trash_name":"1-3_hidden.txt","original_path":".cogx/plugins.json","deleted_at":1000},
            {"trash_name":"1-1_ok.txt","original_path":"other.txt","deleted_at":2000}
        ]"#,
    )?;
    let service = TrashService::load(&workspace);
    assert!(service.load_warning().is_some());
    let entries = service.snapshot().entries;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].trash_name, "1-1_ok.txt");
    assert_eq!(entries[0].original_path, "notes/ok.txt");
    assert_eq!(service.snapshot().size_bytes, 2);
    // 非法条目无法通过 restore 访问
    assert!(service.restore("../evil.txt").is_err());
    assert!(service.restore("1-2_evil.txt").is_err());
    let _ = fs::remove_dir_all(workspace.parent().unwrap_or(&workspace));
    Ok(())
}

// 覆盖：快照与列表、总体积一致；复原目标被目录占用时拒绝且不覆盖。
#[test]
fn snapshot_matches_list_and_restore_rejects_directory_conflict() -> anyhow::Result<()> {
    let workspace = create_workspace("trash-snapshot")?;
    write_workspace_file(&workspace, "data/a.txt", b"aaa")?;
    let service = TrashService::load(&workspace);
    let entry = service.soft_delete("data/a.txt", 1_772_345_678_000)?;
    let snapshot = service.snapshot();
    assert_eq!(snapshot.entries, service.list());
    assert_eq!(snapshot.size_bytes, service.size_bytes());
    assert_eq!(snapshot.size_bytes, 3);

    fs::create_dir_all(workspace.join("data").join("a.txt"))?;
    let result = service.restore(&entry.trash_name);
    assert!(result.is_err());
    assert_eq!(service.list().len(), 1);
    let _ = fs::remove_dir_all(workspace.parent().unwrap_or(&workspace));
    Ok(())
}
