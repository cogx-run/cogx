use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::PluginName;
use super::SourceId;
use super::invalid;

/// 插件标识：`<来源>.<插件名>`，在工作区内唯一。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct PluginId(String);

impl PluginId {
    /// 解析并规范化 `source.plugin-name`，含多个点或未规范化都拒绝。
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

    /// 由来源标识与插件名拼出规范化插件标识。
    pub fn from_parts(source: &SourceId, plugin_name: &PluginName) -> Self {
        Self(format!("{}.{}", source.as_str(), plugin_name.as_str()))
    }

    /// 拆出插件标识中的来源部分并重新校验。
    pub fn source(&self) -> anyhow::Result<SourceId> {
        let Some((source_text, _)) = self.0.split_once('.') else {
            return Err(invalid("plugin id is missing a dot"));
        };
        SourceId::parse(source_text)
    }

    /// 拆出插件标识中的插件名部分并重新校验。
    pub fn plugin_name(&self) -> anyhow::Result<PluginName> {
        let Some((_, plugin_name_text)) = self.0.split_once('.') else {
            return Err(invalid("plugin id is missing a dot"));
        };
        PluginName::parse(plugin_name_text)
    }

    /// 返回插件标识的原始字符串。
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
