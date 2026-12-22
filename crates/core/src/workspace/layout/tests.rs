// 工作区目录布局初始化的单元测试。

use super::RECOMMENDED_GITIGNORE;
use super::WORKSPACE_SUBDIRS;
use super::WorkspaceLayoutOutcome;
use super::ensure_workspace_layout;
use super::has_hidden_component;
use super::read_workspace_meta;
use super::update_main_window_state;
use super::write_workspace_meta;
use crate::contract::ErrorCode;
use crate::contract::MainWindowState;
use crate::contract::WorkspaceMeta;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;
use cogx_fs as fs;
use std::path::Path;
use std::path::PathBuf;

// 在临时根下创建指定名称的工作区目录。
fn create_workspace_dir(root: &Path, name: &str) -> anyhow::Result<PathBuf> {
    let dir = root.join(name);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

// 覆盖：首次初始化返回 Created，再次初始化返回 Existing 且不覆盖已有元数据。
#[test]
fn ensure_layout_reports_created_and_existing() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-layout")?;
    let created = ensure_workspace_layout(&root, 100, true)?;
    assert_eq!(created, WorkspaceLayoutOutcome::Created);
    let existing = ensure_workspace_layout(&root, 200, false)?;
    assert_eq!(existing, WorkspaceLayoutOutcome::Existing);
    // 已有 workspace.json 不被覆盖，created_at 保持首次值
    let meta_raw = fs::read_to_string(root.join(".cogx").join("workspace.json"))?;
    let meta: WorkspaceMeta = serde_json::from_str(&meta_raw)?;
    assert_eq!(meta.created_at, 100);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：新建布局补齐 7 个子目录、三个默认登记文件与推荐 .gitignore。
#[test]
fn ensure_layout_creates_default_dirs_files_and_gitignore() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-layout-create")?;
    let outcome = ensure_workspace_layout(&root, 42, true)?;
    assert_eq!(outcome, WorkspaceLayoutOutcome::Created);
    for subdir in WORKSPACE_SUBDIRS {
        assert!(
            root.join(".cogx").join(subdir).is_dir(),
            "missing workspace subdir {subdir}"
        );
    }
    let meta_raw = fs::read_to_string(root.join(".cogx").join("workspace.json"))?;
    let meta: WorkspaceMeta = serde_json::from_str(&meta_raw)?;
    assert_eq!(meta.created_at, 42);
    assert!(meta.main_window.is_none());
    assert!(meta.preferences.clear_auth_on_update);
    assert_eq!(
        fs::read_to_string(root.join(".cogx").join("plugins.json"))?,
        "[]\n"
    );
    assert_eq!(
        fs::read_to_string(root.join(".cogx").join("presets.json"))?,
        "[]\n"
    );
    let dock: crate::contract::DockConfig =
        serde_json::from_str(&fs::read_to_string(root.join(".cogx").join("dock.json"))?)?;
    assert_eq!(dock, crate::contract::DockConfig::default());
    assert_eq!(
        fs::read_to_string(root.join(".gitignore"))?,
        RECOMMENDED_GITIGNORE
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：已存在的元数据文件与根 .gitignore 一个字不动，仅补缺失项。
#[test]
fn ensure_layout_preserves_existing_files_and_gitignore() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-layout-existing")?;
    fs::write(root.join(".gitignore"), "node_modules/\n")?;
    let cogx_dir = root.join(".cogx");
    fs::create_dir_all(cogx_dir.join("plugins"))?;
    fs::write(cogx_dir.join("workspace.json"), "{\"created_at\":7}\n")?;
    fs::write(cogx_dir.join("plugins.json"), "[\"keep\"]\n")?;

    let outcome = ensure_workspace_layout(&root, 99, true)?;
    assert_eq!(outcome, WorkspaceLayoutOutcome::Existing);
    assert_eq!(
        fs::read_to_string(root.join(".gitignore"))?,
        "node_modules/\n"
    );
    assert_eq!(
        fs::read_to_string(cogx_dir.join("workspace.json"))?,
        "{\"created_at\":7}\n"
    );
    assert_eq!(
        fs::read_to_string(cogx_dir.join("plugins.json"))?,
        "[\"keep\"]\n"
    );
    for subdir in WORKSPACE_SUBDIRS {
        assert!(cogx_dir.join(subdir).is_dir());
    }
    assert_eq!(fs::read_to_string(cogx_dir.join("presets.json"))?, "[]\n");
    assert!(cogx_dir.join("dock.json").is_file());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：write_gitignore=false（打开已有工作区）时不写 .gitignore。
#[test]
fn ensure_layout_skips_gitignore_when_not_registering() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-layout-open")?;
    let outcome = ensure_workspace_layout(&root, 7, false)?;
    assert_eq!(outcome, WorkspaceLayoutOutcome::Created);
    assert!(!root.join(".gitignore").exists());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：缺失目录、文件、被占用的 .cogx 与软链 .cogx 都按对应错误码拒绝。
#[test]
fn ensure_layout_rejects_invalid_workspace_roots() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-layout-invalid")?;
    let missing = root.join("missing");
    let missing_result = ensure_workspace_layout(&missing, 1, true);
    assert!(missing_result.is_err());
    if let Err(error) = missing_result {
        assert_eq!(error_code(&error), Some(ErrorCode::NotFound));
    }

    let file_path = root.join("not-a-dir.txt");
    fs::write(&file_path, "x")?;
    let file_result = ensure_workspace_layout(&file_path, 1, true);
    assert!(file_result.is_err());
    if let Err(error) = file_result {
        assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));
    }

    let broken = create_workspace_dir(&root, "broken")?;
    fs::write(broken.join(".cogx"), "not a directory")?;
    let broken_result = ensure_workspace_layout(&broken, 1, true);
    assert!(broken_result.is_err());
    if let Err(error) = broken_result {
        assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));
    }

    #[cfg(unix)]
    {
        let linked = create_workspace_dir(&root, "linked")?;
        let target = create_workspace_dir(&root, "target")?;
        std::os::unix::fs::symlink(&target, linked.join(".cogx"))?;
        let linked_result = ensure_workspace_layout(&linked, 1, true);
        assert!(linked_result.is_err());
        if let Err(error) = linked_result {
            assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));
        }
    }
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：路径任一段以点开头即判定为隐藏组件。
#[test]
fn detects_hidden_path_components() {
    assert!(has_hidden_component(Path::new("/Users/mo/.hidden/work")));
    assert!(has_hidden_component(Path::new(".cogx")));
    assert!(has_hidden_component(Path::new("/tmp/.hidden")));
    assert!(!has_hidden_component(Path::new("/Users/mo/work")));
    assert!(!has_hidden_component(Path::new("/")));
}

// 覆盖：主窗状态写入后读回，并保留创建时间与偏好字段。
#[test]
fn updates_main_window_state_preserving_other_meta_fields() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-meta-window")?;
    ensure_workspace_layout(&root, 100, true)?;
    let mut meta = read_workspace_meta(&root);
    meta.preferences.clear_auth_on_update = false;
    write_workspace_meta(&root, &meta)?;
    let state = MainWindowState {
        x: 120.0,
        y: 80.0,
        w: 1280.0,
        h: 800.0,
        maximized: true,
    };
    update_main_window_state(&root, state)?;
    let loaded = read_workspace_meta(&root);
    assert_eq!(loaded.main_window, Some(state));
    assert_eq!(loaded.created_at, 100);
    assert!(!loaded.preferences.clear_auth_on_update);
    let raw = fs::read_to_string(root.join(".cogx").join("workspace.json"))?;
    let parsed: WorkspaceMeta = serde_json::from_str(&raw)?;
    assert_eq!(parsed.main_window.as_ref().map(|item| item.w), Some(1280.0));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：workspace.json 缺失或损坏时返回默认元数据，不阻断主窗打开。
#[test]
fn reads_missing_or_corrupted_workspace_meta_as_default() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-meta-corrupt")?;
    let missing = read_workspace_meta(&root);
    assert!(missing.main_window.is_none());
    assert_eq!(missing.created_at, 0);
    fs::create_dir_all(root.join(".cogx"))?;
    fs::write(root.join(".cogx").join("workspace.json"), "{bad")?;
    let corrupted = read_workspace_meta(&root);
    assert!(corrupted.main_window.is_none());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
