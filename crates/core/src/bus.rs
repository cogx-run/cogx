use std::collections::HashMap;

use crate::contract::EventName;
use crate::contract::PageConnectionId;
use crate::contract::PluginId;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::contract::identifiers::is_valid_label;
use crate::error::CogxError;

/// 每个实例允许的订阅数上限；超出返回 `TOO_MANY`。
pub const MAX_SUBSCRIPTIONS_PER_INSTANCE: usize = 256;

/// `emit` 单次载荷上限 1 MB；超出返回 `TOO_LARGE`。
pub const MAX_EMIT_DATA_BYTES: usize = 1024 * 1024;

/// 一条事件订阅，绑定在页面连接与实例上。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subscription {
    pub id: u64,
    pub connection: PageConnectionId,
    pub workspace_id: WorkspaceId,
    pub plugin_id: PluginId,
    pub callback_id: u64,
    pub events: Vec<EventName>,
}

/// 定向解析结果：命中的接收者与没有送达的原始目标写法。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetResolution {
    pub recipients: Vec<PluginId>,
    pub missing: Vec<String>,
}

struct TargetPattern {
    source: String,
    name: String,
    all: bool,
}

/// 事件总线：按页面连接维护订阅表，按目标插件筛选出需要推送的连接。
#[derive(Debug, Default)]
pub struct EventBus {
    subscriptions: HashMap<(PageConnectionId, u64), Subscription>,
}

impl EventBus {
    pub fn new() -> Self {
        Self {
            subscriptions: HashMap::new(),
        }
    }

    /// 登记订阅；同一连接同一 id 重复登记时覆盖旧记录（重连重放安全）。
    pub fn subscribe(
        &mut self,
        connection: PageConnectionId,
        workspace_id: WorkspaceId,
        plugin_id: PluginId,
        id: u64,
        callback_id: u64,
        events: Vec<EventName>,
    ) -> anyhow::Result<()> {
        if events.is_empty() {
            return Err(
                CogxError::invalid_argument("events.on requires at least one event").into(),
            );
        }
        let key = (connection, id);
        let mut instance_count = 0usize;
        for (existing_key, subscription) in &self.subscriptions {
            if existing_key == &key {
                continue;
            }
            let same_instance =
                subscription.workspace_id == workspace_id && subscription.plugin_id == plugin_id;
            if same_instance {
                instance_count += 1;
            }
        }
        if instance_count >= MAX_SUBSCRIPTIONS_PER_INSTANCE {
            return Err(CogxError::new(
                crate::contract::ErrorCode::TooMany,
                "too many event subscriptions for instance",
            )
            .into());
        }
        let subscription = Subscription {
            id,
            connection,
            workspace_id,
            plugin_id,
            callback_id,
            events,
        };
        self.subscriptions.insert(key, subscription);
        Ok(())
    }

    /// 解绑当前连接上的指定订阅；不存在时返回 false，保持幂等。
    pub fn unsubscribe(&mut self, connection: PageConnectionId, id: u64) -> bool {
        self.subscriptions.remove(&(connection, id)).is_some()
    }

    /// 连接断开时清掉它名下的所有订阅。
    pub fn remove_connection(&mut self, connection: PageConnectionId) -> usize {
        let mut targets: Vec<(PageConnectionId, u64)> = Vec::new();
        for key in self.subscriptions.keys() {
            if key.0 == connection {
                targets.push(*key);
            }
        }
        let mut removed = 0usize;
        for key in targets {
            if self.subscriptions.remove(&key).is_some() {
                removed += 1;
            }
        }
        removed
    }

    /// 返回指定工作区内、订阅了该事件且属于目标插件集合的页面连接（去重并排序）。
    pub fn subscribed_connections(
        &self,
        event: &EventName,
        workspace_id: &WorkspaceId,
        recipients: &[PluginId],
    ) -> Vec<PageConnectionId> {
        let mut connections: Vec<PageConnectionId> = Vec::new();
        for subscription in self.subscriptions.values() {
            // 插件标识只在单个工作区内唯一，必须按令牌身份的 workspace_id 过滤，防止跨区串事件。
            if &subscription.workspace_id != workspace_id {
                continue;
            }
            if !recipients.contains(&subscription.plugin_id) {
                continue;
            }
            if !subscription.events.contains(event) {
                continue;
            }
            if !connections.contains(&subscription.connection) {
                connections.push(subscription.connection);
            }
        }
        connections.sort();
        connections
    }

    /// 当前全部连接上的订阅总数，供测试与状态展示使用。
    pub fn subscription_count(&self) -> usize {
        self.subscriptions.len()
    }
}

/// 解析 `emit` 的 `targets`：每个写法都必须命中至少一个运行中的插件。
///
/// `*` 等价广播，即使当前工作区没有运行中的插件也算成功。
pub fn resolve_targets(
    patterns: &[String],
    sender_source: &SourceId,
    running_plugins: &[PluginId],
) -> anyhow::Result<TargetResolution> {
    let mut recipients: Vec<PluginId> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    for pattern_text in patterns {
        let pattern = parse_target_pattern(pattern_text, sender_source)?;
        if pattern.all {
            for candidate in running_plugins {
                if !recipients.contains(candidate) {
                    recipients.push(candidate.clone());
                }
            }
            continue;
        }
        let mut matched = false;
        for candidate in running_plugins {
            if matches_candidate(&pattern, candidate) {
                matched = true;
                if !recipients.contains(candidate) {
                    recipients.push(candidate.clone());
                }
            }
        }
        if !matched {
            missing.push(pattern_text.clone());
        }
    }
    Ok(TargetResolution {
        recipients,
        missing,
    })
}

fn parse_target_pattern(pattern: &str, sender_source: &SourceId) -> anyhow::Result<TargetPattern> {
    if pattern.is_empty() {
        return Err(CogxError::invalid_argument("emit target must not be empty").into());
    }
    if pattern == "*" {
        return Ok(TargetPattern {
            source: "*".to_string(),
            name: "*".to_string(),
            all: true,
        });
    }
    let mut source = sender_source.as_str().to_string();
    let mut name = pattern.to_string();
    if let Some((source_part, name_part)) = pattern.split_once('.') {
        if source_part.is_empty() || name_part.is_empty() || name_part.contains('.') {
            return Err(CogxError::invalid_argument(format!(
                "invalid emit target pattern: {pattern}"
            ))
            .into());
        }
        if !is_valid_source_pattern(source_part) {
            return Err(CogxError::invalid_argument(format!(
                "invalid emit target source: {pattern}"
            ))
            .into());
        }
        source = source_part.to_string();
        name = name_part.to_string();
    }
    if !is_valid_name_pattern(&name) {
        return Err(
            CogxError::invalid_argument(format!("invalid emit target pattern: {pattern}")).into(),
        );
    }
    Ok(TargetPattern {
        source,
        name,
        all: false,
    })
}

fn matches_candidate(pattern: &TargetPattern, candidate: &PluginId) -> bool {
    let source = match candidate.source() {
        Ok(value) => value,
        Err(_) => return false,
    };
    let plugin_name = match candidate.plugin_name() {
        Ok(value) => value,
        Err(_) => return false,
    };
    let source_ok = pattern.source == "*" || pattern.source == source.as_str();
    if !source_ok {
        return false;
    }
    if pattern.name == "*" {
        return true;
    }
    if let Some(prefix) = pattern.name.strip_suffix('*') {
        return plugin_name.as_str().starts_with(prefix);
    }
    pattern.name == plugin_name.as_str()
}

fn is_valid_source_pattern(value: &str) -> bool {
    if value == "*" {
        return true;
    }
    is_valid_label(value)
}

fn is_valid_name_pattern(value: &str) -> bool {
    if value == "*" {
        return true;
    }
    if let Some(prefix) = value.strip_suffix('*') {
        return is_valid_label(prefix);
    }
    is_valid_label(value)
}

#[cfg(test)]
mod tests {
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
            2,
            vec![event("ping")?],
        )?;
        assert_eq!(bus.remove_connection(connection), 1);
        assert_eq!(bus.subscription_count(), 0);
        Ok(())
    }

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
            1,
            vec![event("ping")?],
        )?;
        bus.subscribe(
            connection_b,
            workspace_b.clone(),
            plugin_id.clone(),
            1,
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
                index as u64,
                vec![event("ping")?],
            )?;
        }
        let result = bus.subscribe(
            connection,
            workspace_id,
            plugin_id,
            9999,
            9999,
            vec![event("ping")?],
        );
        assert!(result.is_err());
        Ok(())
    }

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
}
