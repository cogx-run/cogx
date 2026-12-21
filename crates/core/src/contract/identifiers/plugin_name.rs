use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::invalid;
use super::is_valid_label;

/// 插件名：即 `plugins/` 下的目录名，受 RFC 1123 子集约束。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct PluginName(String);

impl PluginName {
    /// 插件名最大长度：60 个字符，给克隆追号等派生名留出域名标签空间。
    pub const MAX_LEN: usize = 60;

    /// 校验非空、长度上限与标签字符规则。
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

    /// 返回插件目录名的原始字符串。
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
