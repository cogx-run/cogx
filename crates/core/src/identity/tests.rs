// 本模块单元测试：通过 super 访问父模块私有实现。

use super::RunningInstance;
use super::Token;
use super::TokenIdentity;
use super::TokenTable;
use super::WindowKind;
use crate::contract::InstanceState;
use crate::contract::PluginId;
use crate::contract::PluginMode;
use crate::contract::PluginName;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;

fn plugin_identity(
    workspace_id: WorkspaceId,
    plugin_name: PluginName,
    _domain: &str,
) -> anyhow::Result<TokenIdentity> {
    Ok(TokenIdentity::plugin(
        workspace_id,
        SourceId::local(),
        plugin_name,
        PluginMode::Dock,
        "workspace-w-00".to_string(),
    ))
}

fn parse_token(value: &str) -> anyhow::Result<Token> {
    Token::parse(value)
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

// 覆盖：新建实例从 loading 起步，mark_ready 后转 ready 且重复调用幂等。
#[test]
fn running_instance_starts_loading_and_becomes_ready() -> anyhow::Result<()> {
    let workspace_id = WorkspaceId::parse("w-00")?;
    let source = SourceId::local();
    let plugin_name = PluginName::parse("my-tool")?;
    let token = parse_token("0123456789abcdef0123456789abcdef")?;
    let mut instance = RunningInstance::new(
        workspace_id,
        source,
        plugin_name,
        PluginMode::Dock,
        "workspace-w-00".to_string(),
        token,
        1765584000123,
    );

    assert_eq!(instance.plugin_id, PluginId::parse("local.my-tool")?);
    assert_eq!(instance.source.as_str(), "local");
    assert_eq!(instance.plugin_name.as_str(), "my-tool");
    assert_eq!(instance.state, InstanceState::Loading);
    assert!(instance.page_connections.is_empty());
    assert!(!instance.page_ready_recorded);

    instance.mark_ready()?;
    assert_eq!(instance.state, InstanceState::Ready);
    // 重复握手保持 ready
    instance.mark_ready()?;
    assert_eq!(instance.state, InstanceState::Ready);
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

    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("my-tool")?;
    let identity = plugin_identity(
        workspace_id.clone(),
        plugin_name,
        "my-tool.local.w-00.localhost",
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
    assert!(WindowKind::Control.is_host_window());
    assert!(WindowKind::Workspace.is_host_window());
    assert!(WindowKind::Presets.is_host_window());
    assert!(WindowKind::DialogNotify.is_host_window());
    assert!(WindowKind::DialogConfirm.is_host_window());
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

// 覆盖：形态切换原地替换身份位置字段，令牌保持不变。
#[test]
fn token_table_updates_identity_without_changing_token() -> anyhow::Result<()> {
    let mut table = TokenTable::new();
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("my-tool")?;
    let identity = plugin_identity(
        workspace_id.clone(),
        plugin_name.clone(),
        "my-tool.local.w-00.localhost",
    )?;
    let token = table.issue(identity)?;
    let next_identity = TokenIdentity::plugin(
        workspace_id,
        SourceId::local(),
        plugin_name,
        PluginMode::Solo,
        "solo-w-00-my-tool".to_string(),
    );
    assert!(table.update_identity(&token, next_identity));
    let updated = table.lookup(&token);
    assert!(updated.is_some());
    if let Some(identity) = updated {
        assert_eq!(identity.window_kind, Some(WindowKind::Solo));
        assert_eq!(identity.plugin_mode, Some(PluginMode::Solo));
        assert_eq!(identity.window_label.as_deref(), Some("solo-w-00-my-tool"));
    }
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
    let identity = plugin_identity(workspace_id, plugin_name, "my-tool.local.w-00.localhost")?;
    let plugin_token = table.issue(identity)?;

    assert!(table.revoke(&plugin_token));
    assert!(table.lookup(&plugin_token).is_none());
    assert!(table.lookup(&host_token).is_some());
    assert!(!table.revoke(&plugin_token));
    Ok(())
}

fn running_instance(
    workspace_id: WorkspaceId,
    plugin_name: PluginName,
    token_text: &str,
) -> anyhow::Result<RunningInstance> {
    let token = parse_token(token_text)?;
    Ok(RunningInstance::new(
        workspace_id,
        SourceId::local(),
        plugin_name,
        PluginMode::Dock,
        "workspace-w-00".to_string(),
        token,
        1765584000123,
    ))
}

// 覆盖：同域重复登记被拒，首次 mark_ready 返回 transitioned=true，page_ready 只记一次。
#[test]
fn instance_table_rejects_duplicate_domain_and_marks_ready_once() -> anyhow::Result<()> {
    let mut table = super::InstanceTable::new();
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_name = PluginName::parse("pet")?;
    let instance = running_instance(
        workspace_id.clone(),
        plugin_name.clone(),
        "0123456789abcdef0123456789abcdef",
    )?;
    assert_eq!(instance.domain(), "pet.local.w-00.localhost");
    table.register(instance)?;

    // 同域第二个实例直接拒绝
    let duplicate = running_instance(
        workspace_id.clone(),
        plugin_name,
        "fedcba9876543210fedcba9876543210",
    )?;
    assert!(table.register(duplicate).is_err());

    let first = table.mark_ready("pet.local.w-00.localhost")?;
    assert!(first.transitioned);
    assert_eq!(first.started_at, 1765584000123);
    let second = table.mark_ready("pet.local.w-00.localhost")?;
    assert!(!second.transitioned);
    assert_eq!(
        table
            .lookup_by_domain("pet.local.w-00.localhost")
            .map(|item| item.state),
        Some(InstanceState::Ready)
    );
    assert!(table.mark_ready("ghost.local.w-00.localhost").is_err());

    // page_ready 只在启动阶段记一次，多页面导航不重复记录
    assert!(table.mark_page_ready("pet.local.w-00.localhost")?);
    assert!(!table.mark_page_ready("pet.local.w-00.localhost")?);
    assert!(table.mark_page_ready("ghost.local.w-00.localhost").is_err());
    Ok(())
}

// 覆盖：实例表维护页面连接去重/摘除，并按工作区过滤运行中的插件标识。
#[test]
fn instance_table_tracks_connections_and_workspace_plugins() -> anyhow::Result<()> {
    use super::InstanceTable;
    use crate::contract::PageConnectionId;

    let mut table = InstanceTable::new();
    let workspace_a = WorkspaceId::parse("w-00")?;
    let workspace_b = WorkspaceId::parse("w-01")?;
    let pet = running_instance(
        workspace_a.clone(),
        PluginName::parse("pet")?,
        "0123456789abcdef0123456789abcdef",
    )?;
    let clock = running_instance(
        workspace_a.clone(),
        PluginName::parse("clock")?,
        "11111111111111111111111111111111",
    )?;
    let other = running_instance(
        workspace_b.clone(),
        PluginName::parse("pet")?,
        "22222222222222222222222222222222",
    )?;
    table.register(clock)?;
    table.register(pet)?;
    table.register(other)?;

    let first = PageConnectionId(1);
    let second = PageConnectionId(2);
    assert!(table.add_connection("pet.local.w-00.localhost", first));
    assert!(table.add_connection("pet.local.w-00.localhost", first));
    assert!(table.add_connection("pet.local.w-00.localhost", second));
    let connections = table
        .lookup_by_domain("pet.local.w-00.localhost")
        .map(|item| item.page_connections.clone());
    assert_eq!(connections, Some(vec![first, second]));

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
    assert_eq!(table.all().len(), 3);
    assert_eq!(table.len(), 3);
    Ok(())
}
