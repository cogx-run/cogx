use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::CogxError;

const BASE36_ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

fn invalid(message: impl Into<String>) -> anyhow::Error {
    CogxError::invalid_argument(message).into()
}

fn is_lower_alnum(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}

fn is_base36(byte: u8) -> bool {
    byte.is_ascii_digit() || byte.is_ascii_lowercase()
}

/// RFC 1123 子集标签校验：1–60 个字符，只含小写字母、数字和连字符，首尾必须是字母或数字。
///
/// 插件名、来源模式与事件目标前缀共用这同一套规则，避免各处重复实现。
pub fn is_valid_label(value: &str) -> bool {
    if value.is_empty() || value.len() > PluginName::MAX_LEN {
        return false;
    }
    let bytes = value.as_bytes();
    let first = bytes[0];
    let last = bytes[bytes.len() - 1];
    if !is_lower_alnum(first) || !is_lower_alnum(last) {
        return false;
    }
    for byte in bytes {
        if !is_lower_alnum(*byte) && *byte != b'-' {
            return false;
        }
    }
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct WorkspaceId(String);

impl WorkspaceId {
    pub const PREFIX: &str = "w-";
    pub const LENGTH: usize = 4;
    pub const POOL_SIZE: usize = 36 * 36;

    pub fn parse(value: &str) -> anyhow::Result<Self> {
        let bytes = value.as_bytes();
        if bytes.len() != Self::LENGTH {
            return Err(invalid(format!(
                "workspace id must be {} characters, got {}",
                Self::LENGTH,
                bytes.len()
            )));
        }
        if bytes[0] != b'w' || bytes[1] != b'-' {
            return Err(invalid("workspace id must start with w-"));
        }
        if !is_base36(bytes[2]) || !is_base36(bytes[3]) {
            return Err(invalid(
                "workspace id suffix must be two lowercase base36 characters",
            ));
        }
        Ok(Self(value.to_string()))
    }

    /// 从 `w-00` 起按 base36 顺序找最小可用值；池满直接报错，不扩位。
    pub fn allocate(used: &[WorkspaceId]) -> anyhow::Result<Self> {
        for index in 0..Self::POOL_SIZE {
            let candidate = Self::from_index(index)?;
            let mut occupied = false;
            for item in used {
                if item == &candidate {
                    occupied = true;
                    break;
                }
            }
            if !occupied {
                return Ok(candidate);
            }
        }
        Err(CogxError::new(
            crate::contract::ErrorCode::TooMany,
            "workspace id pool exhausted",
        )
        .into())
    }

    fn from_index(index: usize) -> anyhow::Result<Self> {
        if index >= Self::POOL_SIZE {
            return Err(invalid(format!("workspace id index out of range: {index}")));
        }
        let high = BASE36_ALPHABET[index / 36] as char;
        let low = BASE36_ALPHABET[index % 36] as char;
        let value = format!("w-{high}{low}");
        Self::parse(&value)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for WorkspaceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for WorkspaceId {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for WorkspaceId {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<WorkspaceId> for String {
    fn from(value: WorkspaceId) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct SourceId(String);

impl SourceId {
    pub const LOCAL: &str = "local";

    pub fn parse(value: &str) -> anyhow::Result<Self> {
        if value != Self::LOCAL {
            return Err(invalid(format!(
                "source id is not enabled yet: {value}; only local is supported"
            )));
        }
        Ok(Self(value.to_string()))
    }

    pub fn local() -> Self {
        Self(Self::LOCAL.to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SourceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for SourceId {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for SourceId {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<SourceId> for String {
    fn from(value: SourceId) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct PluginName(String);

impl PluginName {
    pub const MAX_LEN: usize = 60;

    pub fn parse(value: &str) -> anyhow::Result<Self> {
        if value.is_empty() {
            return Err(invalid("plugin name must not be empty"));
        }
        if value.len() > Self::MAX_LEN {
            return Err(invalid(format!(
                "plugin name must be at most {} characters, got {}",
                Self::MAX_LEN,
                value.len()
            )));
        }
        if !is_valid_label(value) {
            return Err(invalid(
                "plugin name must contain only lowercase letters, digits and hyphens, and start and end with a letter or digit",
            ));
        }
        Ok(Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PluginName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for PluginName {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for PluginName {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<PluginName> for String {
    fn from(value: PluginName) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct PluginId(String);

impl PluginId {
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        let Some((source_text, plugin_name_text)) = value.split_once('.') else {
            return Err(invalid(
                "plugin id must be in <source>.<plugin-name> format",
            ));
        };
        if plugin_name_text.contains('.') {
            return Err(invalid("plugin id must contain exactly one dot"));
        }
        let source = SourceId::parse(source_text)?;
        let plugin_name = PluginName::parse(plugin_name_text)?;
        let normalized = Self::from_parts(&source, &plugin_name);
        if normalized.as_str() != value {
            return Err(invalid("plugin id is not normalized"));
        }
        Ok(normalized)
    }

    pub fn from_parts(source: &SourceId, plugin_name: &PluginName) -> Self {
        Self(format!("{}.{}", source.as_str(), plugin_name.as_str()))
    }

    pub fn source(&self) -> anyhow::Result<SourceId> {
        let Some((source_text, _)) = self.0.split_once('.') else {
            return Err(invalid("plugin id is missing a dot"));
        };
        SourceId::parse(source_text)
    }

    pub fn plugin_name(&self) -> anyhow::Result<PluginName> {
        let Some((_, plugin_name_text)) = self.0.split_once('.') else {
            return Err(invalid("plugin id is missing a dot"));
        };
        PluginName::parse(plugin_name_text)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PluginId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for PluginId {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for PluginId {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<PluginId> for String {
    fn from(value: PluginId) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PluginMode {
    #[default]
    Dock,
    Solo,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct EventName(String);

impl EventName {
    pub const MAX_LEN: usize = 60;
    pub const RESERVED: [&str; 4] = ["show", "hide", "config", "notify-click"];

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
            let allowed =
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_';
            if !allowed {
                return Err(invalid(
                    "event name may only contain letters, digits, hyphens and underscores",
                ));
            }
        }
        Ok(Self(normalized))
    }

    /// 内部保留前缀，不对插件事件 API 开放。
    pub const INTERNAL_PREFIX: &'static str = "_cogx_";

    pub fn parse_for_emit(value: &str) -> anyhow::Result<Self> {
        let event_name = Self::parse(value)?;
        if event_name.is_reserved() || event_name.is_internal() {
            return Err(invalid("reserved event name cannot be emitted"));
        }
        Ok(event_name)
    }

    pub fn is_internal(&self) -> bool {
        self.0.starts_with(Self::INTERNAL_PREFIX)
    }

    pub fn is_reserved(&self) -> bool {
        for reserved in Self::RESERVED {
            if self.0 == reserved {
                return true;
            }
        }
        false
    }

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

#[cfg(test)]
mod tests {
    use super::EventName;
    use super::PluginId;
    use super::PluginMode;
    use super::PluginName;
    use super::SourceId;
    use super::WorkspaceId;
    use super::is_valid_label;

    #[test]
    fn shared_label_validation_enforces_rfc1123_subset() {
        assert!(is_valid_label("local"));
        assert!(is_valid_label("a1-b2"));
        assert!(is_valid_label(&"a".repeat(PluginName::MAX_LEN)));
        assert!(!is_valid_label(""));
        assert!(!is_valid_label(&"a".repeat(PluginName::MAX_LEN + 1)));
        let invalid = ["-a", "a-", "A", "a_b", "a.b", "工具"];
        for value in invalid {
            assert!(!is_valid_label(value), "should reject {value}");
        }
    }

    #[test]
    fn internal_event_prefix_cannot_be_emitted() -> anyhow::Result<()> {
        assert!(super::EventName::parse("_cogx_ping")?.is_internal());
        assert!(super::EventName::parse_for_emit("_cogx_ping").is_err());
        assert!(super::EventName::parse_for_emit("ping").is_ok());
        Ok(())
    }

    #[test]
    fn workspace_id_accepts_valid_values() -> anyhow::Result<()> {
        let values = ["w-00", "w-09", "w-0a", "w-zz"];
        for value in values {
            let id = WorkspaceId::parse(value)?;
            assert_eq!(id.as_str(), value);
            assert_eq!(id.to_string(), value);
        }
        Ok(())
    }

    #[test]
    fn workspace_id_rejects_invalid_values() {
        let values = ["", "w-0", "w-000", "w-0_", "W-00", "w-0A", "x-00", "ww00"];
        for value in values {
            assert!(WorkspaceId::parse(value).is_err(), "should reject {value}");
        }
    }

    #[test]
    fn workspace_id_round_trips_through_json() -> anyhow::Result<()> {
        let id = WorkspaceId::parse("w-0a")?;
        let json = serde_json::to_string(&id)?;
        assert_eq!(json, "\"w-0a\"");
        let parsed: WorkspaceId = serde_json::from_str(&json)?;
        assert_eq!(parsed, id);
        assert!(serde_json::from_str::<WorkspaceId>("\"w-0A\"").is_err());
        Ok(())
    }

    #[test]
    fn workspace_id_allocates_smallest_available() -> anyhow::Result<()> {
        let empty: [WorkspaceId; 0] = [];
        assert_eq!(WorkspaceId::allocate(&empty)?, WorkspaceId::parse("w-00")?);

        let used = vec![WorkspaceId::parse("w-00")?];
        assert_eq!(WorkspaceId::allocate(&used)?, WorkspaceId::parse("w-01")?);

        let used = vec![WorkspaceId::parse("w-00")?, WorkspaceId::parse("w-02")?];
        assert_eq!(WorkspaceId::allocate(&used)?, WorkspaceId::parse("w-01")?);

        let used = vec![WorkspaceId::parse("w-09")?];
        assert_eq!(WorkspaceId::allocate(&used)?, WorkspaceId::parse("w-00")?);

        let used = vec![WorkspaceId::parse("w-00")?, WorkspaceId::parse("w-0a")?];
        assert_eq!(WorkspaceId::allocate(&used)?, WorkspaceId::parse("w-01")?);
        Ok(())
    }

    #[test]
    fn workspace_id_reports_exhausted_pool() -> anyhow::Result<()> {
        let mut used = Vec::new();
        for index in 0..WorkspaceId::POOL_SIZE {
            let id = super::WorkspaceId::from_index(index)?;
            used.push(id);
        }
        assert!(WorkspaceId::allocate(&used).is_err());
        Ok(())
    }

    #[test]
    fn source_id_only_accepts_local() -> anyhow::Result<()> {
        let source = SourceId::parse("local")?;
        assert_eq!(source.as_str(), "local");
        assert_eq!(SourceId::local(), source);
        assert!(SourceId::parse("official").is_err());
        assert!(SourceId::parse("local.local").is_err());
        Ok(())
    }

    #[test]
    fn plugin_name_enforces_rfc1123_subset() -> anyhow::Result<()> {
        let valid = ["a", "a-b", "my-tool-1", "0", "a1b2"];
        for value in valid {
            let name = PluginName::parse(value)?;
            assert_eq!(name.as_str(), value);
        }
        let max_len = "a".repeat(PluginName::MAX_LEN);
        assert!(PluginName::parse(&max_len).is_ok());
        let too_long = "a".repeat(PluginName::MAX_LEN + 1);
        assert!(PluginName::parse(&too_long).is_err());

        let invalid = ["", "-a", "a-", "My-Tool", "my_tool", "my tool", "工具"].as_slice();
        for value in invalid {
            assert!(PluginName::parse(value).is_err(), "should reject {value}");
        }
        Ok(())
    }

    #[test]
    fn plugin_id_parses_and_parts_round_trip() -> anyhow::Result<()> {
        let id = PluginId::parse("local.my-tool")?;
        assert_eq!(id.as_str(), "local.my-tool");
        assert_eq!(id.source()?.as_str(), "local");
        assert_eq!(id.plugin_name()?.as_str(), "my-tool");

        let source = SourceId::local();
        let name = PluginName::parse("my-tool")?;
        assert_eq!(PluginId::from_parts(&source, &name), id);

        let invalid = [
            "local",
            "local.",
            ".tool",
            "local.a.b",
            "official.pomodoro",
            "local.My-Tool",
        ];
        for value in invalid {
            assert!(PluginId::parse(value).is_err(), "should reject {value}");
        }
        Ok(())
    }

    #[test]
    fn plugin_id_round_trips_through_json() -> anyhow::Result<()> {
        let id = PluginId::parse("local.my-tool")?;
        let json = serde_json::to_string(&id)?;
        assert_eq!(json, "\"local.my-tool\"");
        let parsed: PluginId = serde_json::from_str(&json)?;
        assert_eq!(parsed, id);
        assert!(serde_json::from_str::<PluginId>("\"bad\"").is_err());
        Ok(())
    }

    #[test]
    fn plugin_mode_serializes_lowercase() -> anyhow::Result<()> {
        assert_eq!(PluginMode::Dock, PluginMode::default());
        assert_eq!(serde_json::to_string(&PluginMode::Dock)?, "\"dock\"");
        assert_eq!(serde_json::to_string(&PluginMode::Solo)?, "\"solo\"");
        assert_eq!(
            serde_json::from_str::<PluginMode>("\"dock\"")?,
            PluginMode::Dock
        );
        assert!(serde_json::from_str::<PluginMode>("\"other\"").is_err());
        Ok(())
    }

    #[test]
    fn event_name_normalizes_and_validates() -> anyhow::Result<()> {
        let event = EventName::parse("Focus-Done_1")?;
        assert_eq!(event.as_str(), "focus-done_1");
        let max_len = "a".repeat(EventName::MAX_LEN);
        assert!(EventName::parse(&max_len).is_ok());

        let invalid = ["", "a b", "a.b", "a/b", "工具"].as_slice();
        for value in invalid {
            assert!(EventName::parse(value).is_err(), "should reject {value}");
        }
        let too_long = "a".repeat(EventName::MAX_LEN + 1);
        assert!(EventName::parse(&too_long).is_err());
        Ok(())
    }

    #[test]
    fn event_name_protects_reserved_names() -> anyhow::Result<()> {
        for reserved in EventName::RESERVED {
            let event = EventName::parse(reserved)?;
            assert!(event.is_reserved());
            assert!(EventName::parse_for_emit(reserved).is_err());
        }
        let event = EventName::parse_for_emit("Focus-Done")?;
        assert_eq!(event.as_str(), "focus-done");
        Ok(())
    }

    #[test]
    fn event_name_round_trips_through_json() -> anyhow::Result<()> {
        let event = EventName::parse("My-Event")?;
        let json = serde_json::to_string(&event)?;
        assert_eq!(json, "\"my-event\"");
        let parsed: EventName = serde_json::from_str("\"My-Event\"")?;
        assert_eq!(parsed.as_str(), "my-event");
        Ok(())
    }
}
