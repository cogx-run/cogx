// 状态模块单元测试子模块。

use super::create_state;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
use std::fs;

// 覆盖：页面连接编号从 1 开始单调递增。
#[test]
fn connection_ids_start_at_one_and_increase() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-ids")?;
    let state = create_state(root.clone())?;
    assert_eq!(state.next_connection_id(), PageConnectionId(1));
    assert_eq!(state.next_connection_id(), PageConnectionId(2));
    assert_eq!(state.next_connection_id(), PageConnectionId(3));
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：宿主窗口令牌按标签幂等签发、可查身份与工作区存活状态，吊销后令牌失效。
#[test]
fn host_window_tokens_issue_revoke_and_track_workspace_windows() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-host-windows")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let first = state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::Workspace,
        Some(workspace_id.clone()),
        None,
    )?;
    let second = state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::Workspace,
        Some(workspace_id.clone()),
        None,
    )?;
    assert_eq!(first, second);
    assert!(state.has_live_workspace_windows(&workspace_id));
    let identity = state.host_window_identity("workspace-w-00");
    assert!(identity.is_some());
    if let Some((token, identity)) = identity {
        assert_eq!(token, first);
        assert_eq!(identity.window_kind, Some(WindowKind::Workspace));
        assert_eq!(identity.workspace_id, Some(workspace_id.clone()));
    }
    assert!(state.revoke_host_window("workspace-w-00").is_some());
    assert!(state.host_window_token("workspace-w-00").is_none());
    assert!(state.authenticate(first.as_str()).is_none());
    assert!(!state.has_live_workspace_windows(&workspace_id));
    // 控制中心令牌不受工作区窗口吊销影响
    assert!(state.host_window_token("control").is_some());
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

// 覆盖：同标签重签且身份不一致时吊销旧令牌并清理旧连接，避免遗留无主令牌。
#[test]
fn host_window_token_reissue_revokes_stale_token_and_connections() -> anyhow::Result<()> {
    let root = crate::test_support::create_temp_root("state-host-reissue")?;
    let state = create_state(root.join("logs"))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let first = state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::Workspace,
        Some(workspace_id),
        None,
    )?;
    // 模拟旧窗口仍挂着一条宿主连接
    let connection = state.next_connection_id();
    let (sender, _receiver) = tokio::sync::mpsc::unbounded_channel();
    {
        state
            .connections
            .insert_connection_for_test(connection, sender);
    }
    let identity = state.host_window_identity("workspace-w-00");
    assert!(identity.is_some());
    if let Some((_, identity)) = identity {
        state.register_host_connection(connection, &identity);
    }
    // 同标签换成 dialog 身份：旧令牌失效、旧连接被清理、新令牌生效
    let second = state.ensure_host_window_token(
        "workspace-w-00",
        WindowKind::DialogNotify,
        None,
        Some("n-1".to_string()),
    )?;
    assert_ne!(first, second);
    assert!(state.authenticate(first.as_str()).is_none());
    assert!(state.authenticate(second.as_str()).is_some());
    assert_eq!(state.connections.host_connection_count(), 0);
    assert_eq!(state.connections.connection_count(), 0);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
