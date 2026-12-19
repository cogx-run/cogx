use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// 插件配置键值表：透明序列化为普通 JSON 对象，键按字典序稳定输出。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(transparent)]
#[ts(export)]
pub struct PluginConfig(pub BTreeMap<String, Value>);

// ============================================================================
// 单元测试
// ============================================================================

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::PluginConfig;

    // 覆盖：默认配置序列化为空对象并能反序列化回来。
    #[test]
    fn plugin_config_default_serializes_to_empty_object() -> anyhow::Result<()> {
        let config = PluginConfig::default();
        let value = serde_json::to_value(&config)?;
        assert_eq!(value, serde_json::json!({}));
        let parsed: PluginConfig = serde_json::from_str("{}")?;
        assert_eq!(parsed, config);
        Ok(())
    }

    // 覆盖：数字、布尔、字符串等扁平配置值 JSON 往返不丢失。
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
        assert_eq!(parsed.0.get("workMinutes"), Some(&serde_json::json!(25)));
        Ok(())
    }
}
