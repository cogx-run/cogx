// 状态模块单元测试子模块。

use super::create_state;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::WorkspaceId;
use crate::contract::WorkspaceRecord;
use crate::identity::WindowKind;
use cogx_fs as fs;
use std::sync::Arc;

// 覆盖：工作区空闲判断综合存活窗口令牌与运行实例，任一存在都不算空闲。
#[test]
fn workspace_is_idle_requires_no_runtime_instances_or_windows() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-workspace-idle")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let workspace_dir = root.join("ws");
    fs::create_dir_all(workspace_dir.join(".cogx").join("plugins"))?;
    let record = WorkspaceRecord {
        workspace_id: workspace_id.clone(),
        name: "idle".to_string(),
        path: workspace_dir.to_string_lossy().to_string(),
        last_opened_at: None,
    };
    let runtime = crate::runtime::workspace::WorkspaceRuntime::load(
        record,
        Arc::clone(&state.mount_sources),
        state.built_in_root.clone(),
    )?;
    {
        let mut workspaces = state.workspace.runtimes_mut();
        workspaces.insert(workspace_id.clone(), runtime);
    }
    assert!(state.workspace_is_idle(&workspace_id));
    // 主窗处于 Opening 阶段时不算空闲，等待窗口层创建主窗期间禁止自动卸载。
    state.workspace.mark_window_opening(&workspace_id);
    assert!(!state.workspace_is_idle(&workspace_id));
    let _window_token = state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::Workspace,
        Some(workspace_id.clone()),
        None,
    )?;
    // 主窗令牌签发后 Opening 阶段清除，由存活主窗令牌决定非空闲。
    assert!(state.workspace.window_phase(&workspace_id).is_none());
    assert!(!state.workspace_is_idle(&workspace_id));
    assert!(state.revoke_host_window("workspace-w-00").is_some());
    assert!(state.workspace_is_idle(&workspace_id));
    let registered = state.register_local_instance(
        &workspace_id,
        &PluginName::parse("idle-demo")?,
        PluginMode::Solo,
        "solo-w-00-idle-demo".to_string(),
    )?;
    assert!(!state.workspace_is_idle(&workspace_id));
    state.terminate_instance(&registered.domain, None, false, |_| {});
    assert!(state.workspace_is_idle(&workspace_id));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：工作区未打开时注销也能收集已安装与已添加到工作区插件标识，供清理 Weblet 站点数据。
#[test]
fn collects_site_profile_plugin_ids_without_open_runtime() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-site-profile-ids")?;
    let log_root = root.join("logs");
    let workspace_dir = root.join("ws");
    fs::create_dir_all(workspace_dir.join(".cogx").join("plugins").join("alpha"))?;
    fs::write(
        workspace_dir
            .join(".cogx")
            .join("plugins")
            .join("alpha")
            .join("index.html"),
        "<!DOCTYPE html><html><body>alpha</body></html>",
    )?;
    fs::write(
        workspace_dir.join(".cogx").join("plugins.json"),
        r#"[{"source":"local","plugin_name":"alpha","added":true,"enabled":true},{"source":"local","plugin_name":"beta","added":true,"enabled":true}]"#,
    )?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let record = WorkspaceRecord {
        workspace_id: workspace_id.clone(),
        name: "unregister".to_string(),
        path: workspace_dir.to_string_lossy().to_string(),
        last_opened_at: None,
    };
    let state = Arc::new(create_state(log_root)?);
    assert!(!state.is_workspace_open(&workspace_id));
    let plugin_ids = state.collect_site_profile_plugin_ids(&workspace_id, &record);
    assert!(
        plugin_ids.contains(&crate::contract::PluginId::parse("local.alpha")?),
        "installed plugin should be collected"
    );
    assert!(
        plugin_ids.contains(&crate::contract::PluginId::parse("local.beta")?),
        "added plugin should be collected"
    );
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：工作区关闭时关闭并回收文件预览与详情窗口令牌，运行时一并卸载。
#[test]
fn close_workspace_revokes_auxiliary_windows() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-close-aux")?;
    let log_root = root.join("logs");
    let workspace_dir = root.join("ws");
    fs::create_dir_all(workspace_dir.join(".cogx").join("plugins"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let records = vec![WorkspaceRecord {
        workspace_id: workspace_id.clone(),
        name: "aux".to_string(),
        path: workspace_dir.to_string_lossy().to_string(),
        last_opened_at: None,
    }];
    fs::create_dir_all(&log_root)?;
    crate::file::write_json_atomic(&log_root.join("workspaces.json"), &records)?;
    let state = create_state(log_root)?;
    state.open_workspace(&workspace_id)?;
    let file_token = state.ensure_host_window_token(
        "file-w-00-abc",
        WindowKind::FilePreview,
        Some(workspace_id.clone()),
        None,
    )?;
    let detail_token = state.ensure_host_window_token(
        "detail-w-00-plugin-abc",
        WindowKind::Detail,
        Some(workspace_id.clone()),
        None,
    )?;
    let labels = state.workspace_auxiliary_window_labels(&workspace_id);
    assert_eq!(labels.len(), 2);
    assert!(labels.contains(&"file-w-00-abc".to_string()));
    assert!(labels.contains(&"detail-w-00-plugin-abc".to_string()));
    assert!(!state.workspace_is_idle(&workspace_id));
    state.close_workspace(&workspace_id)?;
    assert!(state.host_window_token("file-w-00-abc").is_none());
    assert!(state.host_window_token("detail-w-00-plugin-abc").is_none());
    assert!(state.authenticate(file_token.as_str()).is_none());
    assert!(state.authenticate(detail_token.as_str()).is_none());
    assert!(
        state
            .workspace_auxiliary_window_labels(&workspace_id)
            .is_empty()
    );
    assert!(!state.has_workspace_runtime(&workspace_id));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：故障挂起记录支持去重判断、取出、放回与清理。
#[test]
fn manages_pending_faults() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-faults")?;
    let state = create_state(root.join("logs"))?;
    let fault = crate::contract::PluginFault {
        kind: crate::contract::PluginFaultKind::PageStateTimeout,
        workspace_id: WorkspaceId::parse("w-00")?,
        plugin_id: crate::contract::PluginId::parse("local.pet")?,
        domain: "pet.local.w-00.localhost".to_string(),
        message: "ready handshake timed out".to_string(),
    };
    assert!(!state.has_pending_fault(&fault));
    state.remember_fault("n-1".to_string(), fault.clone());
    assert!(state.has_pending_fault(&fault));
    assert_eq!(state.take_fault("n-1"), Some(fault.clone()));
    assert!(!state.has_pending_fault(&fault));
    state.restore_fault("n-1".to_string(), fault.clone());
    state.forget_fault("n-1");
    assert!(!state.has_pending_fault(&fault));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：插件内存估算按插件域读写，清理后快照不再包含该实例。
#[test]
fn stores_and_clears_plugin_memory() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-memory")?;
    let state = create_state(root.join("logs"))?;
    let domain = "demo.local.w-00.localhost".to_string();
    {
        let mut memory = state.plugin_resources.plugin_memory();
        memory.insert(domain.clone(), 4096);
    }
    assert_eq!(state.plugin_memory_bytes(&domain), Some(4096));
    assert_eq!(state.plugin_memory_snapshot().len(), 1);
    state.clear_plugin_memory(&domain);
    assert_eq!(state.plugin_memory_bytes(&domain), None);
    assert!(state.plugin_memory_snapshot().is_empty());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
