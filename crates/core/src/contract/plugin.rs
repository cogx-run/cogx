use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::identifiers::PluginId;
use super::identifiers::PluginMode;
use super::identifiers::PluginName;
use super::identifiers::SourceId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginEntry {
    pub source: SourceId,
    pub plugin_name: PluginName,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub default_mode: Option<PluginMode>,
    #[serde(default)]
    pub open_with_workspace: bool,
    #[serde(default)]
    pub navbar: Option<bool>,
    #[serde(default)]
    pub auto_reload: bool,
}

impl PluginEntry {
    /// 磁盘上不重复存 plugin_id，加载时由 source 与 plugin_name 拼一次。
    pub fn plugin_id(&self) -> PluginId {
        PluginId::from_parts(&self.source, &self.plugin_name)
    }
}

#[cfg(test)]
mod tests {
    use super::PluginEntry;
    use crate::contract::identifiers::PluginId;
    use crate::contract::identifiers::PluginMode;
    use crate::contract::identifiers::PluginName;
    use crate::contract::identifiers::SourceId;

    #[test]
    fn plugin_entry_defaults_missing_optional_fields() -> anyhow::Result<()> {
        let entry: PluginEntry =
            serde_json::from_str("{\"source\":\"local\",\"plugin_name\":\"my-tool\"}")?;
        assert_eq!(entry.source, SourceId::local());
        assert_eq!(entry.plugin_name, PluginName::parse("my-tool")?);
        assert!(!entry.enabled);
        assert_eq!(entry.default_mode, None);
        assert!(!entry.open_with_workspace);
        assert_eq!(entry.navbar, None);
        assert!(!entry.auto_reload);
        assert_eq!(entry.plugin_id(), PluginId::parse("local.my-tool")?);

        let value = serde_json::to_value(&entry)?;
        assert_eq!(
            value,
            serde_json::json!({
                "source": "local",
                "plugin_name": "my-tool",
                "enabled": false,
                "default_mode": null,
                "open_with_workspace": false,
                "navbar": null,
                "auto_reload": false
            })
        );
        Ok(())
    }

    #[test]
    fn plugin_entry_round_trips() -> anyhow::Result<()> {
        let entry = PluginEntry {
            source: SourceId::local(),
            plugin_name: PluginName::parse("my-tool")?,
            enabled: true,
            default_mode: Some(PluginMode::Solo),
            open_with_workspace: true,
            navbar: Some(false),
            auto_reload: true,
        };
        let reparsed: PluginEntry = serde_json::from_str(&serde_json::to_string(&entry)?)?;
        assert_eq!(reparsed, entry);
        Ok(())
    }

    #[test]
    fn plugin_entry_rejects_invalid_identity() {
        let missing_source = serde_json::from_str::<PluginEntry>("{\"plugin_name\":\"my-tool\"}");
        assert!(missing_source.is_err());
        let bad_action = serde_json::from_str::<PluginEntry>(
            "{\"source\":\"official\",\"plugin_name\":\"my-tool\"}",
        );
        assert!(bad_action.is_err());
        let bad_name =
            serde_json::from_str::<PluginEntry>("{\"source\":\"local\",\"plugin_name\":\"Bad\"}");
        assert!(bad_name.is_err());
    }
}
