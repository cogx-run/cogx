use super::super::WorkspaceRegistry;
use super::create_workspace_dir;
use super::registry_path;
use crate::contract::ErrorCode;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceMeta;
use crate::contract::WorkspaceRecord;
use crate::file::normalize_path_key;
use crate::file::write_atomic;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;
use crate::workspace::layout::RECOMMENDED_GITIGNORE;
use crate::workspace::layout::WORKSPACE_SUBDIRS;
use cogx_fs as fs;

// 覆盖：登记时重建 .cogx 布局、顺序分配短 ID、写盘并可重新加载。
#[test]
fn register_creates_layout_allocates_ids_and_persists() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-register")?;
    let path = registry_path(&root);
    let mut registry = WorkspaceRegistry::load(path.clone());
    assert!(registry.records().is_empty());
    assert!(registry.load_warning().is_none());

    let first_dir = create_workspace_dir(&root, "first-workspace")?;
    let first = registry.register(&first_dir, None, false)?;
    assert_eq!(first.workspace_id, WorkspaceId::parse("w-00")?);
    assert_eq!(first.name, "first-workspace");
    let canonical_first = fs::canonicalize(&first_dir)?;
    assert_eq!(first.path, canonical_first.to_string_lossy().to_string());
    assert!(first.last_opened_at.is_some());
    assert!(!first.open_on_startup);

    let cogx_dir = first_dir.join(".cogx");
    for subdir in WORKSPACE_SUBDIRS {
        assert!(
            cogx_dir.join(subdir).is_dir(),
            "missing workspace subdir {subdir}"
        );
    }
    let meta_raw = fs::read_to_string(cogx_dir.join("workspace.json"))?;
    let meta: WorkspaceMeta = serde_json::from_str(&meta_raw)?;
    assert!(meta.created_at > 0);
    assert!(meta.main_window.is_none());
    assert!(meta.preferences.clear_auth_on_update);
    assert_eq!(fs::read_to_string(cogx_dir.join("plugins.json"))?, "[]\n");
    assert_eq!(fs::read_to_string(cogx_dir.join("presets.json"))?, "[]\n");
    assert_eq!(
        fs::read_to_string(first_dir.join(".gitignore"))?,
        RECOMMENDED_GITIGNORE
    );

    let second_dir = create_workspace_dir(&root, "second-workspace")?;
    let second = registry.register(&second_dir, Some("工作区二"), true)?;
    assert_eq!(second.workspace_id, WorkspaceId::parse("w-01")?);
    assert_eq!(second.name, "工作区二");
    assert!(second.open_on_startup);
    assert_eq!(registry.records().len(), 2);
    assert_eq!(registry.records()[0], first);

    let reloaded = WorkspaceRegistry::load(path);
    assert!(reloaded.load_warning().is_none());
    assert_eq!(reloaded.records(), registry.records());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：重复路径/名称、空名、缺失目录、文件与点目录路径都拒绝且不改内存。
#[test]
fn register_rejects_duplicate_path_name_and_invalid_inputs() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-reject")?;
    let path = registry_path(&root);
    let mut registry = WorkspaceRegistry::load(path);
    let dir_alpha = create_workspace_dir(&root, "alpha")?;
    let alpha = registry.register(&dir_alpha, Some("Alpha"), false)?;

    // 同一目录的等价写法命中去重校验
    let duplicate_path = registry.register(&dir_alpha.join("."), None, false);
    assert!(duplicate_path.is_err());
    if let Err(error) = duplicate_path {
        assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));
    }

    let dir_beta = create_workspace_dir(&root, "beta")?;
    let duplicate_name = registry.register(&dir_beta, Some("Alpha"), false);
    assert!(duplicate_name.is_err());
    if let Err(error) = duplicate_name {
        assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));
    }

    let empty_name = registry.register(&dir_beta, Some("   "), false);
    assert!(empty_name.is_err());

    let missing_dir = root.join("missing-dir");
    let missing_result = registry.register(&missing_dir, None, false);
    assert!(missing_result.is_err());
    if let Err(error) = missing_result {
        assert_eq!(error_code(&error), Some(ErrorCode::NotFound));
    }

    let file_path = root.join("not-a-dir.txt");
    fs::write(&file_path, "x")?;
    let file_result = registry.register(&file_path, None, false);
    assert!(file_result.is_err());
    if let Err(error) = file_result {
        assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));
    }

    let hidden_root = create_workspace_dir(&root, ".hidden")?;
    let hidden_workspace = create_workspace_dir(&hidden_root, "ws")?;
    let hidden_result = registry.register(&hidden_workspace, None, false);
    assert!(hidden_result.is_err());
    if let Err(error) = hidden_result {
        assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));
    }

    // 所有失败尝试都不改变内存记录
    assert_eq!(registry.records().len(), 1);
    assert_eq!(registry.records()[0], alpha);

    let beta = registry.register(&dir_beta, None, false)?;
    assert_eq!(beta.name, "beta");
    assert_eq!(beta.workspace_id.as_str(), "w-01");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：写盘失败时内存记录与短 ID 不被占用，修复磁盘后可重新登记。
#[test]
fn register_keeps_memory_when_persist_fails() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-persist-fail")?;
    let path = registry_path(&root);
    fs::create_dir_all(&path)?;
    let mut registry = WorkspaceRegistry::load(path.clone());
    assert!(registry.load_warning().is_some());
    let dir = create_workspace_dir(&root, "ws")?;
    let result = registry.register(&dir, None, false);
    assert!(result.is_err());
    assert!(registry.records().is_empty());
    assert!(dir.join(".cogx").is_dir());

    fs::remove_dir_all(&path)?;
    let record = registry.register(&dir, None, false)?;
    assert_eq!(record.workspace_id.as_str(), "w-00");
    assert_eq!(registry.records().len(), 1);
    let reloaded = WorkspaceRegistry::load(path);
    assert!(reloaded.load_warning().is_none());
    assert_eq!(reloaded.records(), registry.records());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：登记表缺失返回空表，损坏或部分无效时保留有效记录并给出警告。
#[test]
fn load_handles_missing_corrupt_and_partial_files() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-load")?;
    let missing = root.join("missing.json");
    let registry = WorkspaceRegistry::load(missing);
    assert!(registry.records().is_empty());
    assert!(registry.load_warning().is_none());

    let corrupt = root.join("corrupt.json");
    fs::write(&corrupt, "{not json")?;
    let registry = WorkspaceRegistry::load(corrupt);
    assert!(registry.records().is_empty());
    assert!(registry.load_warning().is_some());

    let wrong_shape = root.join("wrong-shape.json");
    fs::write(&wrong_shape, "{\"workspace_id\":\"w-00\"}")?;
    let registry = WorkspaceRegistry::load(wrong_shape);
    assert!(registry.records().is_empty());
    assert!(registry.load_warning().is_some());

    let partial = root.join("partial.json");
    let valid = WorkspaceRecord {
        workspace_id: WorkspaceId::parse("w-00")?,
        name: "ok".to_string(),
        path: "/tmp/ok".to_string(),
        last_opened_at: None,
        open_on_startup: false,
    };
    let raw = format!(
        "[{{\"workspace_id\":\"bad\"}},{}]",
        serde_json::to_string(&valid)?
    );
    fs::write(&partial, raw)?;
    let registry = WorkspaceRegistry::load(partial);
    assert_eq!(registry.records(), &[valid]);
    assert!(registry.load_warning().is_some());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：注销释放的短 ID 优先复用，1296 个池满后返回 TOO_MANY。
#[test]
fn register_reuses_released_id_and_rejects_exhausted_pool() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-pool")?;
    let reused_path = registry_path(&root);
    let existing_dir = create_workspace_dir(&root, "existing")?;
    let existing_canonical = fs::canonicalize(&existing_dir)?
        .to_string_lossy()
        .to_string();
    let records = vec![WorkspaceRecord {
        workspace_id: WorkspaceId::parse("w-01")?,
        name: "existing".to_string(),
        path: existing_canonical,
        last_opened_at: None,
        open_on_startup: false,
    }];
    write_atomic(&reused_path, &serde_json::to_vec_pretty(&records)?)?;
    let mut registry = WorkspaceRegistry::load(reused_path);
    let new_dir = create_workspace_dir(&root, "fresh")?;
    let record = registry.register(&new_dir, None, false)?;
    assert_eq!(record.workspace_id, WorkspaceId::parse("w-00")?);

    let alphabet = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut full_records: Vec<WorkspaceRecord> = Vec::new();
    for high in alphabet {
        for low in alphabet {
            let id_text = format!("w-{}{}", *high as char, *low as char);
            full_records.push(WorkspaceRecord {
                workspace_id: WorkspaceId::parse(&id_text)?,
                name: id_text.clone(),
                path: root.join(&id_text).to_string_lossy().to_string(),
                last_opened_at: None,
                open_on_startup: false,
            });
        }
    }
    assert_eq!(full_records.len(), WorkspaceId::POOL_SIZE);
    let mut full_registry = WorkspaceRegistry {
        path: root.join("full-workspaces.json"),
        records: full_records,
        load_warning: None,
    };
    let overflow_dir = create_workspace_dir(&root, "overflow")?;
    let result = full_registry.register(&overflow_dir, None, false);
    assert!(result.is_err());
    if let Err(error) = result {
        assert_eq!(error_code(&error), Some(ErrorCode::TooMany));
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：路径比较键去除尾部斜杠，并按平台大小写规则归一化。
#[test]
fn normalize_path_key_follows_platform_case_rules() {
    let left = normalize_path_key("/Users/Mo/Work/");
    let right = normalize_path_key("/users/mo/work");
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        assert_eq!(left, right);
    } else {
        assert_ne!(left, right);
    }
    assert_eq!(normalize_path_key("/"), "/");
    assert_eq!(normalize_path_key(""), "");
    if cfg!(target_os = "windows") {
        assert_eq!(
            normalize_path_key("C:\\Users\\Mo\\Work"),
            normalize_path_key("c:/users/mo/work")
        );
    }
}
