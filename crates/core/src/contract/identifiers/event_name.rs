use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::invalid;

/// 事件名：统一小写，只允许字母、数字、连字符与下划线。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct EventName(String);

impl EventName {
    /// 事件名最大长度。
    pub const MAX_LEN: usize = 60;
    /// 保留事件名：插件不能通过 emit 发送。
    pub const RESERVED: [&str; 4] = [
        crate::contract::events::PLUGIN_EVENT_VISIBILITY_CHANGE,
        crate::contract::events::PLUGIN_EVENT_CONFIG_CHANGE,
        crate::contract::events::PLUGIN_EVENT_INSTANCE_CHANGE,
        crate::contract::events::PLUGIN_EVENT_NOTIFY_CLICK,
    ];

    /// 统一转小写并校验长度与字符集。
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        let normalized = value.to_ascii_lowercase();
        if normalized.is_empty() {
            return Err(invalid("event name must not be empty"));
        }
        if normalized.len() > Self::MAX_LEN {
            return Err(invalid(format!(
                "event name must be at most {} characters, got {}",
                Self::MAX_LEN,
                normalized.len()
            )));
        }
        for byte in normalized.bytes() {
            let allowed = byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || byte == b'-'
                || byte == b'_'
                || byte == b'.';
            if !allowed {
                return Err(invalid(
                    "event name may only contain letters, digits, dots, hyphens and underscores",
                ));
            }
        }
        Ok(Self(normalized))
    }

    /// 内部保留前缀，不对插件事件 API 开放。
    pub const INTERNAL_PREFIX: &'static str = "_cogx_";

    /// 供 `events.emit` 使用：保留事件名与内部前缀禁止发出。
    pub fn parse_for_emit(value: &str) -> anyhow::Result<Self> {
        let event_name = Self::parse(value)?;
        if event_name.is_reserved() || event_name.is_internal() {
            return Err(invalid("reserved event name cannot be emitted"));
        }
        Ok(event_name)
    }

    /// 供 `events.on` 使用：`_cogx_` 内部保留事件既不能发送也不能订阅。
    pub fn parse_for_subscribe(value: &str) -> anyhow::Result<Self> {
        let event_name = Self::parse(value)?;
        if event_name.is_internal() {
            return Err(invalid("internal event name cannot be subscribed"));
        }
        Ok(event_name)
    }

    /// 判断事件名是否属于宿主内部保留前缀 `_cogx_`。
    pub fn is_internal(&self) -> bool {
        self.0.starts_with(Self::INTERNAL_PREFIX)
    }

    /// 判断事件名是否命中保留名单。
    pub fn is_reserved(&self) -> bool {
        for reserved in Self::RESERVED {
            if self.0 == reserved {
                return true;
            }
        }
        false
    }

    /// 返回事件名的原始字符串。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EventName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for EventName {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for EventName {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<EventName> for String {
    fn from(value: EventName) -> Self {
        value.0
    }
}
