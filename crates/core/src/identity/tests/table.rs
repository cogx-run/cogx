use super::super::TokenIdentity;
use super::super::TokenTable;
use super::super::WindowKind;
use super::parse_token;
use super::plugin_identity;
use crate::contract::InstanceState;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::WorkspaceId;

// 覆盖：令牌表区分宿主窗口身份与插件身份，并可由身份推导插件域与标识。
#[test]
fn token_table_issues_and_looks_up_host_and_plugin_tokens() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    assert!(table.is_empty());

    let host_token = table.issue(TokenIdentity::control("control".to_string()))?;
    let host_identity = table.lookup(&host_token);
    assert!(host_identity.is_some());
    if let Some(identity) = host_identity {
        assert!(identity.is_host_window());
        assert!(!identity.is_plugin());
        assert_eq!(identity.window_kind, Some(WindowKind::Control));
        assert_eq!(identity.window_label.as_deref(), Some("control"));
        assert_eq!(identity.workspace_id, None);
        assert_eq!(identity.plugin_mode, None);
        assert_eq!(identity.subject_id, None);
        assert_eq!(identity.plugin_id(), None);
        assert_eq!(identity.domain(), None);
    }
    assert_eq!(table.token_for_label("control"), Some(host_token.clone()));

    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("my-tool")?;
    let identity = plugin_identity(
        workspace_id,
        plugin_name,
        PluginMode::Dock,
        "workspace-w-00",
    )?;
    let plugin_token = table.issue(identity)?;
    assert_ne!(plugin_token, host_token);
    let plugin_identity = table.lookup(&plugin_token);
    assert!(plugin_identity.is_some());
    if let Some(identity) = plugin_identity {
        assert!(!identity.is_host_window());
        assert!(identity.is_plugin());
        assert_eq!(identity.window_kind, Some(WindowKind::DockPlugin));
        assert_eq!(identity.plugin_mode, Some(PluginMode::Dock));
        assert_eq!(identity.window_label.as_deref(), Some("workspace-w-00"));
        assert_eq!(
            identity.domain().as_deref(),
            Some("my-tool.local.w-00.localhost")
        );
        assert_eq!(
            identity.plugin_id(),
            Some(PluginId::parse("local.my-tool")?)
        );
    }
    assert_eq!(table.len(), 2);
    Ok(())
}

// 覆盖：形态切换原地替换身份位置字段，令牌保持不变，辅助索引同步更新。
#[test]
fn token_table_updates_identity_without_changing_token() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("my-tool")?;
    let identity = plugin_identity(
        workspace_id.clone(),
        plugin_name.clone(),
        PluginMode::Dock,
        "workspace-w-00",
    )?;
    let token = table.issue(identity)?;
    let next_identity = plugin_identity(
        workspace_id,
        plugin_name,
        PluginMode::Solo,
        "solo-w-00-my-tool",
    )?;
    assert!(table.update_identity(&token, next_identity));
    let updated = table.lookup(&token);
    assert!(updated.is_some());
    if let Some(identity) = updated {
        assert_eq!(identity.window_kind, Some(WindowKind::Solo));
        assert_eq!(identity.plugin_mode, Some(PluginMode::Solo));
        assert_eq!(identity.window_label.as_deref(), Some("solo-w-00-my-tool"));
    }
    assert_eq!(
        table
            .lookup_by_domain("my-tool.local.w-00.localhost")
            .map(|item| item.plugin_mode),
        Some(Some(PluginMode::Solo))
    );
    let missing = parse_token("ffffffffffffffffffffffffffffffff")?;
    assert!(!table.update_identity(&missing, TokenIdentity::control("control".to_string())));
    Ok(())
}

// 覆盖：吊销只移除目标令牌，其他令牌保持有效，重复吊销返回 false。
#[test]
fn token_table_revokes_single_token() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let host_token = table.issue(TokenIdentity::control("control".to_string()))?;
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("my-tool")?;
    let identity = plugin_identity(
        workspace_id,
        plugin_name,
        PluginMode::Dock,
        "workspace-w-00",
    )?;
    let plugin_token = table.issue(identity)?;

    assert!(table.revoke(&plugin_token));
    assert!(table.lookup(&plugin_token).is_none());
    assert!(table.lookup(&host_token).is_some());
    assert!(!table.revoke(&plugin_token));
    assert!(table.token_for_label("control").is_some());
    Ok(())
}

// 覆盖：同标签重复签发宿主窗口令牌被拒，已有令牌与数量保持不变。
#[test]
fn token_table_rejects_duplicate_host_window_label() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let first = table.issue(TokenIdentity::control("control".to_string()))?;
    let duplicate = TokenIdentity::host_window(
        "control".to_string(),
        WindowKind::Workspace,
        Some(WorkspaceId::parse("w-00")?),
        None,
    );
    assert!(table.issue(duplicate).is_err());
    assert_eq!(table.len(), 1);
    assert_eq!(table.token_for_label("control"), Some(first));

    // 插件身份的窗口标签不进宿主标签索引，不受该约束
    let plugin = plugin_identity(
        WorkspaceId::parse("w-00")?,
        PluginName::parse("alpha")?,
        PluginMode::Dock,
        "solo-w-00-alpha",
    )?;
    assert!(table.issue(plugin).is_ok());
    assert_eq!(table.len(), 2);
    Ok(())
}

// 覆盖：同域重复登记被拒，首次 mark_ready 返回 transitioned=true，page_ready 只记一次。
#[test]
fn token_table_rejects_duplicate_domain_and_marks_ready_once() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("pet")?;
    let instance = plugin_identity(
        workspace_id.clone(),
        plugin_name.clone(),
        PluginMode::Dock,
        "workspace-w-00",
    )?;
    assert_eq!(
        instance.domain().as_deref(),
        Some("pet.local.w-00.localhost")
    );
    table.issue(instance)?;

    // 同域第二个实例直接拒绝
    let duplicate = plugin_identity(
        workspace_id,
        plugin_name,
        PluginMode::Dock,
        "workspace-w-00",
    )?;
    assert!(table.issue(duplicate).is_err());

    let first = table.mark_ready("pet.local.w-00.localhost")?;
    assert!(first.transitioned);
    assert_eq!(first.started_at, 1765584000123);
    let second = table.mark_ready("pet.local.w-00.localhost")?;
    assert!(!second.transitioned);
    assert_eq!(
        table
            .lookup_by_domain("pet.local.w-00.localhost")
            .map(|item| item.state),
        Some(Some(InstanceState::Ready))
    );
    assert!(table.mark_ready("ghost.local.w-00.localhost").is_err());

    // page_ready 只在启动阶段记一次，多页面导航不重复记录
    assert!(table.mark_page_ready("pet.local.w-00.localhost")?);
    assert!(!table.mark_page_ready("pet.local.w-00.localhost")?);
    assert!(table.mark_page_ready("ghost.local.w-00.localhost").is_err());
    Ok(())
}
