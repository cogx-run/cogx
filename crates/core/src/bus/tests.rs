// 本模块单元测试：通过 super 访问父模块私有实现。

use super::EventBus;
use super::resolve_targets;
use crate::contract::EventName;
use crate::contract::PageConnectionId;
use crate::contract::PluginId;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;

fn parse_plugin_id(value: &str) -> anyhow::Result<PluginId> {
    PluginId::parse(value)
}

fn event(value: &str) -> anyhow::Result<EventName> {
    EventName::parse(value)
}

// 覆盖：订阅登记/匹配/幂等解绑，以及连接断开时批量清理名下订阅。
#[test]
fn subscription_lifecycle_and_connection_cleanup() -> anyhow::Result<()> {
    let mut bus = EventBus::new();
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = parse_plugin_id("local.alpha")?;
    let connection = PageConnectionId(1);
    let events = vec![event("ping")?, event("show")?];

    bus.subscribe(
        connection,
        workspace_id.clone(),
        plugin_id.clone(),
        1,
        events,
    )?;
    assert_eq!(bus.subscription_count(), 1);

    let matched = bus.subscribed_connections(
        &event("ping")?,
        &workspace_id,
        std::slice::from_ref(&plugin_id),
    );
    assert_eq!(matched, vec![connection]);
    let other = parse_plugin_id("local.beta")?;
    assert!(
        bus.subscribed_connections(&event("ping")?, &workspace_id, &[other])
            .is_empty()
    );
    // 同插件标识在另一个工作区不能匹配到当前工作区的订阅
    let other_workspace = WorkspaceId::parse("w-01")?;
    assert!(
        bus.subscribed_connections(
            &event("ping")?,
            &other_workspace,
            std::slice::from_ref(&plugin_id),
        )
        .is_empty()
    );

    // 解绑幂等
    assert!(bus.unsubscribe(connection, 1));
    assert!(!bus.unsubscribe(connection, 1));
    assert_eq!(bus.subscription_count(), 0);

    // 连接断开时清理名下所有订阅
    bus.subscribe(
        connection,
        workspace_id.clone(),
        plugin_id.clone(),
        2,
        vec![event("ping")?],
    )?;
    assert_eq!(bus.remove_connection(connection), 1);
    assert_eq!(bus.subscription_count(), 0);
    Ok(())
}

// 覆盖：相同插件标识在不同工作区互不串订阅。
#[test]
fn subscriptions_are_isolated_by_workspace() -> anyhow::Result<()> {
    let mut bus = EventBus::new();
    let workspace_a = WorkspaceId::parse("w-00")?;
    let workspace_b = WorkspaceId::parse("w-01")?;
    let plugin_id = parse_plugin_id("local.alpha")?;
    let connection_a = PageConnectionId(1);
    let connection_b = PageConnectionId(2);

    bus.subscribe(
        connection_a,
        workspace_a.clone(),
        plugin_id.clone(),
        1,
        vec![event("ping")?],
    )?;
    bus.subscribe(
        connection_b,
        workspace_b.clone(),
        plugin_id.clone(),
        1,
        vec![event("ping")?],
    )?;

    let ping = event("ping")?;
    let matched_a =
        bus.subscribed_connections(&ping, &workspace_a, std::slice::from_ref(&plugin_id));
    let matched_b =
        bus.subscribed_connections(&ping, &workspace_b, std::slice::from_ref(&plugin_id));
    assert_eq!(matched_a, vec![connection_a]);
    assert_eq!(matched_b, vec![connection_b]);
    Ok(())
}

// 覆盖：单实例订阅数达到上限后继续登记报错。
#[test]
fn subscription_limit_returns_too_many() -> anyhow::Result<()> {
    let mut bus = EventBus::new();
    let workspace_id = WorkspaceId::parse("w-00")?;
    let plugin_id = parse_plugin_id("local.alpha")?;
    let connection = PageConnectionId(1);
    for index in 0..super::MAX_SUBSCRIPTIONS_PER_INSTANCE {
        bus.subscribe(
            connection,
            workspace_id.clone(),
            plugin_id.clone(),
            index as u64,
            vec![event("ping")?],
        )?;
    }
    let result = bus.subscribe(
        connection,
        workspace_id,
        plugin_id,
        9999,
        vec![event("ping")?],
    );
    assert!(result.is_err());
    Ok(())
}

// 覆盖：目标解析支持同源前缀、指定来源、来源通配、广播与未命中记录。
#[test]
fn resolve_targets_matches_source_prefix_and_wildcards() -> anyhow::Result<()> {
    let sender_source = SourceId::local();
    let running = vec![
        parse_plugin_id("local.pet")?,
        parse_plugin_id("local.pet-1")?,
        parse_plugin_id("local.pomodoro")?,
    ];

    // 不带点：同源前缀匹配
    let matched = resolve_targets(&["pet*".to_string()], &sender_source, &running)?;
    assert_eq!(
        matched.recipients,
        vec![
            parse_plugin_id("local.pet")?,
            parse_plugin_id("local.pet-1")?
        ]
    );
    assert!(matched.missing.is_empty());

    // 指定来源精确名
    let matched = resolve_targets(&["local.pomodoro".to_string()], &sender_source, &running)?;
    assert_eq!(matched.recipients, vec![parse_plugin_id("local.pomodoro")?]);

    // 任意来源加前缀
    let matched = resolve_targets(&["*.pomodoro*".to_string()], &sender_source, &running)?;
    assert_eq!(matched.recipients, vec![parse_plugin_id("local.pomodoro")?]);

    // 星号等价广播
    let matched = resolve_targets(&["*".to_string()], &sender_source, &running)?;
    assert_eq!(matched.recipients.len(), 3);
    assert!(matched.missing.is_empty());

    // 未命中的目标进入 missing
    let matched = resolve_targets(
        &["local.ghost".to_string(), "pet*".to_string()],
        &sender_source,
        &running,
    )?;
    assert_eq!(matched.missing, vec!["local.ghost".to_string()]);
    assert_eq!(matched.recipients.len(), 2);
    Ok(())
}

// 覆盖：目标解析按命名空间匹配，开发者云身份插件也能被指定命名空间命中。
#[test]
fn resolve_targets_matches_developer_namespace() -> anyhow::Result<()> {
    let sender_source = SourceId::local();
    let running = vec![
        parse_plugin_id("cog-mo7.pet")?,
        parse_plugin_id("local.pet")?,
    ];
    let matched = resolve_targets(&["cog-mo7.*".to_string()], &sender_source, &running)?;
    assert_eq!(matched.recipients, vec![parse_plugin_id("cog-mo7.pet")?]);
    let matched = resolve_targets(&["cog-mo7.pet".to_string()], &sender_source, &running)?;
    assert_eq!(matched.recipients.len(), 1);
    // 通配来源同时命中来源与开发者命名空间。
    let matched = resolve_targets(&["*.pet".to_string()], &sender_source, &running)?;
    assert_eq!(matched.recipients.len(), 2);
    Ok(())
}

// 覆盖：空目标、多段标识与非法字符在解析阶段直接报参数错误。
#[test]
fn resolve_targets_rejects_invalid_patterns() -> anyhow::Result<()> {
    let sender_source = SourceId::local();
    let running = vec![parse_plugin_id("local.pet")?];
    let invalid = ["", "local.a.b", ".pet", "local.", "Bad_Name"];
    for value in invalid {
        assert!(resolve_targets(&[value.to_string()], &sender_source, &running).is_err());
    }
    Ok(())
}
