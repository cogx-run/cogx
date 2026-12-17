use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(transparent)]
#[ts(export)]
pub struct PluginConfig(pub BTreeMap<String, Value>);

#[cfg(test)]
mod tests {
    use super::PluginConfig;

    #[test]
    fn plugin_config_default_serializes_to_empty_object() -> anyhow::Result<()> {
        let config = PluginConfig::default();
        let value = serde_json::to_value(&config)?;
        assert_eq!(value, serde_json::json!({}));
        let parsed: PluginConfig = serde_json::from_str("{}")?;
        assert_eq!(parsed, config);
        Ok(())
    }

    #[test]
    fn plugin_config_round_trips_flat_values() -> anyhow::Result<()> {
        let mut config = PluginConfig::default();
        config
            .0
            .insert("workMinutes".to_string(), serde_json::json!(25));
        config
            .0
            .insert("enableSound".to_string(), serde_json::json!(true));
        config
            .0
            .insert("label".to_string(), serde_json::json!("专注"));
        let json = serde_json::to_string(&config)?;
        let parsed: PluginConfig = serde_json::from_str(&json)?;
        assert_eq!(parsed, config);
        assert_eq!(
            parsed.0.get("workMinutes"),
            Some(&serde_json::json!(25))
        );
        Ok(())
    }
}
