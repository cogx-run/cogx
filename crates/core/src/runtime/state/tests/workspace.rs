// 工作区管理单元测试：更新参数「先校验后落盘」与回滚、注销打开中的工作区。

use super::create_state;
use crate::contract::ErrorCode;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::contract::WorkspaceUpdateParams;
use crate::runtime::state::CoreRuntime;
use crate::test_support::create_temp_root;
use crate::test_support::error_code;
use cogx_fs as fs;
use std::path::PathBuf;
use std::sync::Arc;

// 登记一个名为 demo 的临时工作区，返回（运行时、根目录、工作区短 ID、登记记录）。
fn setup_registered_workspace(
    tag: &str,
) -> anyhow::Result<(CoreRuntime, PathBuf, WorkspaceId, WorkspaceRecord)> {
    let root = create_temp_root(tag)?;
    let state = create_state(root.join("logs"))?;
    let directory = root.join("ws");
    fs::create_dir_all(&directory)?;
    let view = state.register_workspace(directory.to_string_lossy().as_ref(), Some("demo"))?;
    let record = state
        .workspace
        .registry()
        .record_or_not_found(&view.workspace_id)?;
    Ok((state, root, view.workspace_id, record))
}

// 覆盖：任何字段都不传直接拒绝；同传 name 与非法 open_with 时在校验阶段失败，名称不会先被改掉。
#[test]
fn update_workspace_rejects_invalid_prefs_before_renaming() -> anyhow::Result<()> {
    let (state, root, workspace_id, record) =
        setup_registered_workspace("workspace-update-invalid")?;
    let meta_path = PathBuf::from(&record.path)
        .join(".cogx")
        .join("workspace.json");
    let meta_before = fs::read(&meta_path)?;
    let mut empty = WorkspaceUpdateParams {
        workspace_id: workspace_id.clone(),
        name: None,
        clear_auth_on_update: None,
        open_with: None,
        keep_tabs_on_close: None,
        auto_start: None,
        file_open: None,
    };
    let error = state
        .update_workspace(&empty)
        .err()
        .ok_or_else(|| anyhow::anyhow!("empty update should be rejected"))?;
    assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));

    // name 合法但 open_with 为空：预校验失败，既不改名称也不写 workspace.json。
    empty.name = Some("renamed".to_string());
    empty.open_with = Some(Vec::new());
    empty.keep_tabs_on_close = Some(false);
    let error = state
        .update_workspace(&empty)
        .err()
        .ok_or_else(|| anyhow::anyhow!("empty open_with should be rejected"))?;
    assert_eq!(error_code(&error), Some(ErrorCode::InvalidArgument));

    let record = state
        .workspace
        .registry()
        .record_or_not_found(&workspace_id)?;
    assert_eq!(record.name, "demo");
    // 预校验失败发生在任何写盘之前：workspace.json 保持登记时写出的原始内容。
    assert_eq!(fs::read(&meta_path)?, meta_before);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：名称先写盘、偏好写盘失败时把名称回滚到旧值，调用方收到错误且登记表不残留新名字。
#[test]
fn update_workspace_rolls_back_rename_when_prefs_write_fails() -> anyhow::Result<()> {
    let (state, root, workspace_id, record) =
        setup_registered_workspace("workspace-update-rollback")?;
    // 把 workspace.json 占成目录，让偏好写盘的原子替换必然失败。
    let meta_path = PathBuf::from(&record.path)
        .join(".cogx")
        .join("workspace.json");
    fs::remove_file(&meta_path)?;
    fs::create_dir_all(&meta_path)?;

    let params = WorkspaceUpdateParams {
        workspace_id: workspace_id.clone(),
        name: Some("renamed".to_string()),
        clear_auth_on_update: None,
        open_with: None,
        keep_tabs_on_close: Some(false),
        auto_start: None,
        file_open: None,
    };
    let error = state.update_workspace(&params).err().ok_or_else(|| {
        anyhow::anyhow!("meta write should fail when workspace.json is a directory")
    })?;
    assert!(error_code(&error).is_some());

    let after = state
        .workspace
        .registry()
        .record_or_not_found(&workspace_id)?;
    assert_eq!(after.name, "demo");
    assert!(meta_path.is_dir());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：登记工作区时校对插件目录，把源码缺失的非内置已添加记录标回未添加并保留偏好。
#[test]
fn register_workspace_reconciles_missing_plugin_sources() -> anyhow::Result<()> {
    let root = create_temp_root("workspace-register-reconcile")?;
    let state = create_state(root.join("logs"))?;
    let directory = root.join("ws");
    let cogx_dir = directory.join(".cogx");
    fs::create_dir_all(&cogx_dir)?;
    fs::write(
        cogx_dir.join("plugins.json"),
        r#"[{"source":"mount-00000000000000000000000000000001","plugin_name":"alpha","added":true,"enabled":true,"auto_reload":true}]"#,
    )?;
    state.register_workspace(directory.to_string_lossy().as_ref(), Some("demo"))?;
    let raw = fs::read_to_string(cogx_dir.join("plugins.json"))?;
    let entries: Vec<serde_json::Value> = serde_json::from_str(&raw)?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["added"], false);
    assert_eq!(entries[0]["enabled"], true);
    assert_eq!(entries[0]["auto_reload"], true);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：注销已打开的工作区会卸载运行时并移除登记，但磁盘目录与 .cogx 原样保留。
#[test]
fn unregister_open_workspace_unloads_runtime_and_keeps_files() -> anyhow::Result<()> {
    let (state, root, workspace_id, record) =
        setup_registered_workspace("workspace-unregister-open")?;
    const WORKSPACE_ID_TEXT: &str = "w-00";
    assert_eq!(workspace_id.as_str(), WORKSPACE_ID_TEXT);
    let runtime = crate::runtime::workspace::WorkspaceRuntime::load(
        record.clone(),
        Arc::clone(&state.mount_sources),
        state.built_in_root.clone(),
    )?;
    {
        let mut workspaces = state.workspace.runtimes_mut();
        workspaces.insert(workspace_id.clone(), runtime);
    }
    assert!(state.has_workspace_runtime(&workspace_id));
    // 主窗处于 Opening 阶段：关闭时清除窗口阶段标记，不留下“正在打开”的残留状态。
    state.workspace.mark_window_opening(&workspace_id);

    let view = state.unregister_workspace(&workspace_id)?;
    assert_eq!(view.workspace_id.as_str(), WORKSPACE_ID_TEXT);
    assert!(!view.open);
    assert!(!state.has_workspace_runtime(&workspace_id));
    assert!(state.workspace.window_phase(&workspace_id).is_none());
    assert!(state.workspace.registry().record(&workspace_id).is_none());
    // 磁盘文件保留：注销只解除登记，不删除用户目录。
    assert!(PathBuf::from(&record.path).join(".cogx").is_dir());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
