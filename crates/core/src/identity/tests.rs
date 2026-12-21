// 本模块单元测试：覆盖令牌生成解析、统一令牌表的签发/定位/生命周期/连接与授权快照。

use super::Token;
use super::TokenIdentity;
use super::TokenTable;
use super::WindowKind;
use crate::address::solo_window_label;
use crate::address::weblet_window_label;
use crate::contract::AuthRecord;
use crate::contract::InstanceState;
use crate::contract::PageConnectionId;
use crate::contract::PluginConfig;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;

fn parse_token(value: &str) -> anyhow::Result<Token> {
    Token::parse(value)
}

fn plugin_identity(
    workspace_id: WorkspaceId,
    plugin_name: PluginName,
    mode: PluginMode,
    window_label: &str,
) -> anyhow::Result<TokenIdentity> {
    Ok(TokenIdentity::plugin(
        workspace_id,
        SourceId::local(),
        plugin_name,
        mode,
        window_label.to_string(),
    )
    .into_instance(1765584000123, AuthRecord::default()))
}

// 覆盖：生成令牌固定为 32 位小写十六进制且可被 parse 还原。
#[test]
fn token_generates_32_lowercase_hex_chars() -> anyhow::Result<()> {
    let token = Token::generate()?;
    let value = token.as_str();
    assert_eq!(value.len(), 32);
    for byte in value.bytes() {
        assert!(byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    }
    assert_eq!(Token::parse(value)?, token);
    Ok(())
}

// 覆盖：长度不符或含大写/非十六进制字符的令牌一律拒绝。
#[test]
fn token_rejects_malformed_values() {
    assert!(Token::parse("").is_err());
    assert!(Token::parse("abc").is_err());
    assert!(Token::parse(&"0".repeat(31)).is_err());
    assert!(Token::parse(&"0".repeat(33)).is_err());
    assert!(Token::parse(&"G".repeat(32)).is_err());
    assert!(Token::parse(&"A".repeat(32)).is_err());
}

// 覆盖：Debug 输出固定脱敏，不泄露令牌原文。
#[test]
fn token_debug_redacts_secret() -> anyhow::Result<()> {
    let token = parse_token("0123456789abcdef0123456789abcdef")?;
    let debug = format!("{token:?}");
    assert_eq!(debug, "Token(***)");
    assert!(!debug.contains("0123456789"));
    Ok(())
}

// 覆盖：插件令牌条目从 loading 起步，mark_ready 后转 ready 且重复调用幂等。
#[test]
fn plugin_token_entry_starts_loading_and_becomes_ready() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("my-tool")?;
    let mut entry = plugin_identity(
        workspace_id,
        plugin_name,
        PluginMode::Dock,
        "workspace-w-00",
    )?;

    assert_eq!(entry.plugin_id(), Some(PluginId::parse("local.my-tool")?));
    assert_eq!(entry.source.as_ref().map(SourceId::as_str), Some("local"));
    assert_eq!(
        entry.plugin_name.as_ref().map(PluginName::as_str),
        Some("my-tool")
    );
    assert_eq!(entry.state, Some(InstanceState::Loading));
    assert_eq!(entry.started_at, Some(1765584000123));
    assert!(entry.page_connections.is_empty());
    assert!(!entry.page_ready_recorded);
    assert!(entry.auth.is_some());

    entry.mark_ready()?;
    assert_eq!(entry.state, Some(InstanceState::Ready));
    // 重复握手保持 ready
    entry.mark_ready()?;
    assert_eq!(entry.state, Some(InstanceState::Ready));
    Ok(())
}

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

// 覆盖：WindowKind 文本标识覆盖全部窗口类型，宿主窗口判定排除插件承载窗口。
#[test]
fn window_kind_labels_and_host_classification() {
    assert_eq!(WindowKind::Control.as_str(), "control");
    assert_eq!(WindowKind::Workspace.as_str(), "workspace");
    assert_eq!(WindowKind::Presets.as_str(), "presets");
    assert_eq!(WindowKind::Solo.as_str(), "solo");
    assert_eq!(WindowKind::DockPlugin.as_str(), "dock-plugin");
    assert_eq!(WindowKind::DialogNotify.as_str(), "dialog-notify");
    assert_eq!(WindowKind::DialogConfirm.as_str(), "dialog-confirm");
    assert_eq!(WindowKind::DialogFault.as_str(), "dialog-fault");
    assert!(WindowKind::Control.is_host_window());
    assert!(WindowKind::Workspace.is_host_window());
    assert!(WindowKind::Presets.is_host_window());
    assert!(WindowKind::DialogNotify.is_host_window());
    assert!(WindowKind::DialogConfirm.is_host_window());
    assert!(WindowKind::DialogFault.is_host_window());
    assert!(!WindowKind::Solo.is_host_window());
    assert!(!WindowKind::DockPlugin.is_host_window());
}

// 覆盖：通知/确认浮窗身份归属控制中心作用域并携带 subject，工作区窗口身份带 workspace_id。
#[test]
fn token_identity_carries_window_location_and_subject() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let workspace_identity = TokenIdentity::host_window(
        "workspace-w-00".to_string(),
        WindowKind::Workspace,
        Some(workspace_id.clone()),
        None,
    );
    assert!(workspace_identity.is_host_window());
    assert_eq!(workspace_identity.workspace_id, Some(workspace_id));
    assert_eq!(workspace_identity.window_kind, Some(WindowKind::Workspace));
    assert_eq!(workspace_identity.subject_id, None);

    let dialog_identity = TokenIdentity::host_window(
        "confirm-n-2".to_string(),
        WindowKind::DialogConfirm,
        None,
        Some("n-2".to_string()),
    );
    assert!(dialog_identity.is_host_window());
    assert_eq!(dialog_identity.workspace_id, None);
    assert_eq!(dialog_identity.subject_id.as_deref(), Some("n-2"));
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

// 覆盖：令牌表维护页面连接去重/摘除，并按工作区过滤运行中的插件标识。
#[test]
fn token_table_tracks_connections_and_workspace_plugins() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let workspace_a = WorkspaceId::parse("w-00")?;
    let workspace_b = WorkspaceId::parse("w-01")?;
    let pet = plugin_identity(
        workspace_a.clone(),
        PluginName::parse("pet")?,
        PluginMode::Dock,
        "workspace-w-00",
    )?;
    let clock = plugin_identity(
        workspace_a.clone(),
        PluginName::parse("clock")?,
        PluginMode::Dock,
        "workspace-w-00",
    )?;
    let other = plugin_identity(
        workspace_b.clone(),
        PluginName::parse("pet")?,
        PluginMode::Dock,
        "workspace-w-01",
    )?;
    table.issue(clock)?;
    table.issue(pet)?;
    table.issue(other)?;

    let first = PageConnectionId(1);
    let second = PageConnectionId(2);
    assert!(table.add_connection("pet.local.w-00.localhost", first));
    assert!(table.add_connection("pet.local.w-00.localhost", first));
    assert!(table.add_connection("pet.local.w-00.localhost", second));
    let connections = table
        .lookup_by_domain("pet.local.w-00.localhost")
        .map(|item| item.page_connections.clone());
    assert_eq!(connections, Some(vec![first, second]));
    assert_eq!(
        table
            .lookup_by_connection(first)
            .and_then(|entry| entry.plugin_id()),
        Some(PluginId::parse("local.pet")?)
    );

    table.detach_connection(first);
    let connections = table
        .lookup_by_domain("pet.local.w-00.localhost")
        .map(|item| item.page_connections.clone());
    assert_eq!(connections, Some(vec![second]));

    let ids = table.running_plugin_ids(&workspace_a);
    assert_eq!(
        ids,
        vec![
            PluginId::parse("local.clock")?,
            PluginId::parse("local.pet")?
        ]
    );
    assert_eq!(table.plugin_instances().len(), 3);
    assert_eq!(table.all_entries().len(), 3);
    assert_eq!(table.len(), 3);
    Ok(())
}

// 覆盖：按工作区与插件标识定位令牌并同步授权快照；未运行插件更新返回 false。
#[test]
fn token_table_locates_plugin_and_updates_auth_snapshot() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.my-tool")?;
    let plugin_name = PluginName::parse("my-tool")?;
    let identity = plugin_identity(
        workspace_id.clone(),
        plugin_name,
        PluginMode::Solo,
        "solo-w-00-my-tool",
    )?;
    let token = table.issue(identity)?;
    let (found_token, _) = table
        .find_plugin(&workspace_id, &plugin_id)
        .ok_or_else(|| anyhow::anyhow!("plugin token missing"))?;
    assert_eq!(found_token, token);

    let next = AuthRecord {
        quota_mb: 2048,
        ..AuthRecord::default()
    };
    assert!(table.update_auth(&workspace_id, &plugin_id, next));
    assert_eq!(
        table
            .lookup(&token)
            .and_then(|entry| entry.auth)
            .map(|auth| auth.quota_mb),
        Some(2048)
    );
    let missing = PluginId::parse("local.ghost")?;
    assert!(!table.update_auth(&workspace_id, &missing, AuthRecord::default()));
    Ok(())
}

// 覆盖：Solo/Weblet 插件窗口标签单独建索引，同名不同来源标签不冲突，移除与更新同步清理。
#[test]
fn token_table_indexes_plugin_window_labels_by_source() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("site")?;
    let mounted_source = SourceId::parse("mount-0123456789abcdef0123456789abcdef")?;
    let local_plugin_id = PluginId::from_parts(&SourceId::local(), &plugin_name);
    let mounted_plugin_id = PluginId::from_parts(&mounted_source, &plugin_name);
    let local_label = weblet_window_label(&workspace_id, &local_plugin_id);
    let mounted_label = weblet_window_label(&workspace_id, &mounted_plugin_id);
    assert_ne!(local_label, mounted_label);

    let local_identity = TokenIdentity::plugin(
        workspace_id.clone(),
        SourceId::local(),
        plugin_name.clone(),
        PluginMode::Solo,
        local_label.clone(),
    )
    .into_instance(1765584000123, AuthRecord::default());
    let local_token = table.issue(local_identity)?;
    let mounted_identity = TokenIdentity::plugin(
        workspace_id.clone(),
        mounted_source,
        plugin_name.clone(),
        PluginMode::Solo,
        mounted_label.clone(),
    )
    .into_instance(1765584000124, AuthRecord::default());
    let mounted_token = table.issue(mounted_identity)?;

    // 两个同名不同来源的 Weblet 按标签各查各的条目
    let found_local = table.lookup_plugin_by_label(&local_label);
    assert_eq!(
        found_local.as_ref().map(|(token, _)| token),
        Some(&local_token)
    );
    assert_eq!(
        found_local.and_then(|(_, entry)| entry.plugin_id()),
        Some(PluginId::parse("local.site")?)
    );
    let found_mounted = table.lookup_plugin_by_label(&mounted_label);
    assert_eq!(
        found_mounted.as_ref().map(|(token, _)| token),
        Some(&mounted_token)
    );
    assert_eq!(
        found_mounted.and_then(|(_, entry)| entry.plugin_id()),
        Some(mounted_plugin_id.clone())
    );
    // 宿主标签索引不收录插件窗口标签
    assert!(table.lookup_by_label(&local_label).is_none());

    // 插件窗口标签已被占用时，即使域名不同也拒绝签发
    let duplicate_label = TokenIdentity::plugin(
        workspace_id.clone(),
        SourceId::local(),
        PluginName::parse("other")?,
        PluginMode::Solo,
        local_label.clone(),
    );
    assert!(table.issue(duplicate_label).is_err());

    // Dock 插件窗口标签不进插件窗口索引
    let dock = plugin_identity(
        workspace_id.clone(),
        PluginName::parse("dock-demo")?,
        PluginMode::Dock,
        "workspace-w-00",
    )?;
    table.issue(dock)?;
    assert!(table.lookup_plugin_by_label("workspace-w-00").is_none());

    // 形态或标签变更后旧标签索引被清理，新标签可命中
    let moved_label = solo_window_label(&workspace_id, &local_plugin_id);
    let moved_identity = TokenIdentity::plugin(
        workspace_id.clone(),
        SourceId::local(),
        plugin_name,
        PluginMode::Solo,
        moved_label.clone(),
    )
    .into_instance(1765584000123, AuthRecord::default());
    assert!(table.update_identity(&local_token, moved_identity));
    assert!(table.lookup_plugin_by_label(&local_label).is_none());
    assert_eq!(
        table
            .lookup_plugin_by_label(&moved_label)
            .map(|(token, _)| token),
        Some(local_token.clone())
    );

    // 吊销与按域移除都会清理插件窗口标签索引
    assert!(table.revoke(&local_token));
    assert!(table.lookup_plugin_by_label(&moved_label).is_none());
    let mounted_domain = table
        .lookup(&mounted_token)
        .and_then(|entry| entry.domain())
        .ok_or_else(|| anyhow::anyhow!("mounted domain missing"))?;
    assert!(table.remove_by_domain(&mounted_domain).is_some());
    assert!(table.lookup_plugin_by_label(&mounted_label).is_none());
    Ok(())
}

// 覆盖：插件配置快照随令牌条目存取，未运行插件更新返回 false。
#[test]
fn token_table_updates_config_snapshot() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = PluginId::parse("local.my-tool")?;
    let identity = plugin_identity(
        workspace_id.clone(),
        PluginName::parse("my-tool")?,
        PluginMode::Solo,
        "solo-w-00-local-my-tool",
    )?;
    let token = table.issue(identity)?;
    assert_eq!(table.lookup(&token).and_then(|entry| entry.config), None);

    let mut config = PluginConfig::default();
    config
        .0
        .insert("workMinutes".to_string(), serde_json::json!(25));
    assert!(table.update_config(&workspace_id, &plugin_id, config.clone()));
    assert_eq!(
        table.lookup(&token).and_then(|entry| entry.config),
        Some(config)
    );

    let missing = PluginId::parse("local.ghost")?;
    assert!(!table.update_config(&workspace_id, &missing, PluginConfig::default()));
    Ok(())
}
