use super::super::WorkspaceRegistry;
use super::create_workspace_dir;
use super::registry_path;
use crate::contract::ErrorCode;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::file::write_atomic;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;
use crate::workspace::layout::WORKSPACE_SUBDIRS;
use crate::workspace::layout::ensure_workspace_layout;
use cogx_fs as fs;

// 覆盖：打开寻址顺序为短 ID → 名称 → 绝对路径，并更新最后打开时间。
#[test]
fn open_resolves_in_priority_order_and_updates_timestamp() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-open")?;
    let path = registry_path(&root);
    let dir_a = create_workspace_dir(&root, "dir-a")?;
    let dir_b = create_workspace_dir(&root, "dir-b")?;
    ensure_workspace_layout(&dir_a, 1, true)?;
    ensure_workspace_layout(&dir_b, 1, true)?;
    let canonical_a = fs::canonicalize(&dir_a)?.to_string_lossy().to_string();
    let canonical_b = fs::canonicalize(&dir_b)?.to_string_lossy().to_string();
    let records = vec![
        WorkspaceRecord {
            workspace_id: WorkspaceId::parse("w-00")?,
            name: "w-01".to_string(),
            path: canonical_a.clone(),
            last_opened_at: None,
            open_on_startup: false,
        },
        WorkspaceRecord {
            workspace_id: WorkspaceId::parse("w-01")?,
            name: "第二个".to_string(),
            path: canonical_b,
            last_opened_at: None,
            open_on_startup: false,
        },
    ];
    write_atomic(&path, &serde_json::to_vec_pretty(&records)?)?;
    let mut registry = WorkspaceRegistry::load(path.clone());
    assert!(registry.load_warning().is_none());

    // 短 ID 优先于名称：w-01 命中第二条记录
    let by_id = registry.open("w-01")?;
    assert_eq!(by_id.record.workspace_id.as_str(), "w-01");
    assert_eq!(by_id.record.name, "第二个");
    assert!(!by_id.layout_rebuilt);
    assert!(by_id.record.last_opened_at.is_some());

    // 按名称命中
    let by_name = registry.open("第二个")?;
    assert_eq!(by_name.record.workspace_id.as_str(), "w-01");

    // 按绝对路径命中，尾部斜杠归一化
    let by_path = registry.open(&format!("{canonical_a}/"))?;
    assert_eq!(by_path.record.workspace_id.as_str(), "w-00");
    assert!(by_path.record.last_opened_at.is_some());

    let missing = registry.open("ghost");
    assert!(missing.is_err());
    if let Err(error) = missing {
        assert_eq!(error_code(&error), Some(ErrorCode::NotFound));
    }
    let empty = registry.open("   ");
    assert!(empty.is_err());

    let reloaded = WorkspaceRegistry::load(path);
    assert!(reloaded.records()[0].last_opened_at.is_some());
    assert!(reloaded.records()[1].last_opened_at.is_some());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：.cogx 缺失时重建布局；工作区目录消失或落入点目录按 NOT_FOUND 处理。
#[test]
fn open_rebuilds_missing_layout_and_reports_invalid_paths() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-rebuild")?;
    let path = registry_path(&root);
    let mut registry = WorkspaceRegistry::load(path);
    let dir = create_workspace_dir(&root, "rebuild-ws")?;
    let record = registry.register(&dir, None, false)?;

    fs::remove_dir_all(dir.join(".cogx"))?;
    let opened = registry.open(record.workspace_id.as_str())?;
    assert!(opened.layout_rebuilt);
    for subdir in WORKSPACE_SUBDIRS {
        assert!(dir.join(".cogx").join(subdir).is_dir());
    }
    assert!(dir.join(".cogx").join("workspace.json").is_file());
    let second = registry.open(record.workspace_id.as_str())?;
    assert!(!second.layout_rebuilt);

    // 工作区目录被删：报路径失效，不静默重建目录
    fs::remove_dir_all(&dir)?;
    let invalid = registry.open(record.workspace_id.as_str());
    assert!(invalid.is_err());
    if let Err(error) = invalid {
        assert_eq!(error_code(&error), Some(ErrorCode::NotFound));
    }
    assert!(!dir.exists());

    // 手动把工作区移进点目录后，重新打开按失效处理
    let hidden_root = create_workspace_dir(&root, ".hidden")?;
    let hidden_dir = create_workspace_dir(&hidden_root, "ws")?;
    let canonical_hidden = fs::canonicalize(&hidden_dir)?.to_string_lossy().to_string();
    let hidden_path = root.join("global-hidden").join("workspaces.json");
    let hidden_records = vec![WorkspaceRecord {
        workspace_id: WorkspaceId::parse("w-00")?,
        name: "hidden".to_string(),
        path: canonical_hidden,
        last_opened_at: None,
        open_on_startup: false,
    }];
    write_atomic(&hidden_path, &serde_json::to_vec_pretty(&hidden_records)?)?;
    let mut hidden_registry = WorkspaceRegistry::load(hidden_path);
    let hidden_open = hidden_registry.open("hidden");
    assert!(hidden_open.is_err());
    if let Err(error) = hidden_open {
        assert_eq!(error_code(&error), Some(ErrorCode::NotFound));
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：启动开关落盘、最后打开工作区按时间取最大、刷新打开时间写回磁盘。
#[test]
fn startup_toggle_and_last_opened_helpers() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-startup-helpers")?;
    let path = registry_path(&root);
    let mut registry = WorkspaceRegistry::load(path.clone());
    let first_dir = create_workspace_dir(&root, "first")?;
    let second_dir = create_workspace_dir(&root, "second")?;
    let first = registry.register(&first_dir, None, false)?;
    let second = registry.register(&second_dir, None, true)?;

    let toggled = registry.set_open_on_startup(&first.workspace_id, true)?;
    assert!(toggled.open_on_startup);
    let missing = WorkspaceId::parse("w-30")?;
    assert!(registry.set_open_on_startup(&missing, true).is_err());

    // 注册时两条记录 last_opened_at 接近；显式刷新 first 后应成为最后打开
    {
        let mut records = registry.records().to_vec();
        records[0].last_opened_at = Some(100);
        records[1].last_opened_at = Some(200);
        fs::write(&path, serde_json::to_vec_pretty(&records)?)?;
        let mut seeded = WorkspaceRegistry::load(path.clone());
        let last = seeded.last_opened_record();
        assert_eq!(
            last.map(|record| record.workspace_id),
            Some(second.workspace_id.clone())
        );
        seeded.touch_opened(&first.workspace_id)?;
        let reloaded = WorkspaceRegistry::load(path.clone());
        let last_after = reloaded.last_opened_record();
        assert_eq!(
            last_after.map(|record| record.workspace_id),
            Some(first.workspace_id.clone())
        );
        let saved: Vec<WorkspaceRecord> = serde_json::from_str(&fs::read_to_string(&path)?)?;
        assert!(saved[0].open_on_startup);
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：重命名要求非空且唯一，原名保持不写盘。
#[test]
fn renames_workspace_with_unique_name() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-rename")?;
    let path = registry_path(&root);
    let mut registry = WorkspaceRegistry::load(path);
    let first_dir = create_workspace_dir(&root, "first")?;
    let second_dir = create_workspace_dir(&root, "second")?;
    let first = registry.register(&first_dir, Some("Alpha"), false)?;
    let _second = registry.register(&second_dir, Some("Beta"), false)?;

    let renamed = registry.rename(&first.workspace_id, "  新名字  ")?;
    assert_eq!(renamed.name, "新名字");
    assert!(registry.rename(&first.workspace_id, "Beta").is_err());
    assert!(registry.rename(&first.workspace_id, "   ").is_err());
    let missing = WorkspaceId::parse("w-30")?;
    assert!(registry.rename(&missing, "Nope").is_err());
    let reloaded = WorkspaceRegistry::load(registry.path().to_path_buf());
    assert_eq!(reloaded.records()[0].name, "新名字");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：注销移除记录并回收短 ID，重新登记会重新分配最小可用短 ID。
#[test]
fn unregisters_workspace_and_reclaims_short_id() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-unregister")?;
    let path = registry_path(&root);
    let mut registry = WorkspaceRegistry::load(path);
    let first_dir = create_workspace_dir(&root, "first")?;
    let second_dir = create_workspace_dir(&root, "second")?;
    let first = registry.register(&first_dir, None, false)?;
    let second = registry.register(&second_dir, None, false)?;
    let removed = registry.unregister(&first.workspace_id)?;
    assert_eq!(removed.workspace_id, first.workspace_id);
    assert_eq!(registry.records().len(), 1);
    assert!(first_dir.is_dir());
    let replacement_dir = create_workspace_dir(&root, "replacement")?;
    let replacement = registry.register(&replacement_dir, None, false)?;
    assert_eq!(replacement.workspace_id, first.workspace_id);
    assert_eq!(registry.records()[0].workspace_id, second.workspace_id);
    assert_eq!(registry.records()[1].workspace_id, replacement.workspace_id);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：移动目录后路径更新、短 ID 不变；目标已存在或移入自身子树被拒。
#[test]
fn moves_workspace_and_updates_path() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-move")?;
    let path = registry_path(&root);
    let mut registry = WorkspaceRegistry::load(path);
    let original = create_workspace_dir(&root, "original")?;
    let record = registry.register(&original, None, false)?;
    let destination_parent = create_workspace_dir(&root, "destination")?;
    let moved = registry.move_to(&record.workspace_id, &destination_parent)?;
    assert_eq!(moved.workspace_id, record.workspace_id);
    let expected = fs::canonicalize(&destination_parent)?.join("original");
    assert_eq!(moved.path, expected.to_string_lossy().to_string());
    assert!(expected.join(".cogx").is_dir());
    assert!(!original.exists());

    let existing_file = root.join("file.txt");
    fs::write(&existing_file, "x")?;
    assert!(
        registry
            .move_to(&record.workspace_id, &existing_file)
            .is_err()
    );
    assert!(
        registry
            .move_to(&record.workspace_id, &expected.join("nested"))
            .is_err()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：失效工作区可重新定位路径；短 ID、名称与顺序保持不变。
#[test]
fn relocates_workspace_to_new_directory() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-relocate")?;
    let path = registry_path(&root);
    let mut registry = WorkspaceRegistry::load(path);
    let original = create_workspace_dir(&root, "original")?;
    let record = registry.register(&original, Some("Alpha"), false)?;
    let moved_dir = create_workspace_dir(&root, "moved")?;
    let relocated = registry.relocate(&record.workspace_id, &moved_dir)?;
    assert_eq!(relocated.workspace_id, record.workspace_id);
    assert_eq!(relocated.name, "Alpha");
    assert_eq!(
        relocated.path,
        fs::canonicalize(&moved_dir)?.to_string_lossy().to_string()
    );
    assert!(
        registry
            .relocate(&record.workspace_id, &root.join("missing"))
            .is_err()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：重排必须包含全部工作区且不重复，写盘后顺序生效。
#[test]
fn reorders_workspaces_requiring_exact_set() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-reorder")?;
    let path = registry_path(&root);
    let mut registry = WorkspaceRegistry::load(path);
    let first_dir = create_workspace_dir(&root, "first")?;
    let second_dir = create_workspace_dir(&root, "second")?;
    let first = registry.register(&first_dir, None, false)?;
    let second = registry.register(&second_dir, None, false)?;
    let reordered = registry.reorder(&[second.workspace_id.clone(), first.workspace_id.clone()])?;
    assert_eq!(reordered[0].workspace_id, second.workspace_id);
    assert_eq!(reordered[1].workspace_id, first.workspace_id);
    assert!(
        registry
            .reorder(std::slice::from_ref(&second.workspace_id))
            .is_err()
    );
    assert!(
        registry
            .reorder(&[second.workspace_id.clone(), second.workspace_id])
            .is_err()
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
