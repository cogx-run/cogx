use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::DeveloperId;
use super::PluginName;
use super::SourceId;
use super::invalid;

/// 插件标识的命名空间：来源命名空间 `<source>.<plugin-name>`，或开发者命名空间 `<developer-id>.<plugin-name>`。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PluginNamespace {
    /// 来源命名空间：普通插件，身份绑定来源。
    Source(SourceId),
    /// 开发者命名空间：有开发者云身份的插件，身份跨来源稳定。
    Developer(DeveloperId),
}

impl PluginNamespace {
    /// 解析命名空间段：以 `cog-` 前缀开头按开发者云身份处理，否则按来源标识处理。
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        if value.starts_with(DeveloperId::PREFIX) {
            return Ok(Self::Developer(DeveloperId::parse(value)?));
        }
        Ok(Self::Source(SourceId::parse(value)?))
    }

    /// 返回命名空间段的原始文本。
    pub fn as_str(&self) -> &str {
        match self {
            Self::Source(source) => source.as_str(),
            Self::Developer(developer) => developer.as_str(),
        }
    }

    /// 是否为开发者命名空间。
    pub fn is_developer(&self) -> bool {
        matches!(self, Self::Developer(_))
    }

    /// 是否为来源命名空间。
    pub fn is_source(&self) -> bool {
        matches!(self, Self::Source(_))
    }
}

/// 插件标识：`<命名空间>.<插件名>`，第一段为来源标识或开发者云身份。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct PluginId(String);

impl PluginId {
    /// 解析并规范化 `<命名空间>.<plugin-name>`，含多个点或未规范化都拒绝。
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        let Some((namespace_text, plugin_name_text)) = value.split_once('.') else {
            return Err(invalid(
                "plugin id must be in <namespace>.<plugin-name> format",
            ));
        };
        if plugin_name_text.contains('.') {
            return Err(invalid("plugin id must contain exactly one dot"));
        }
        let namespace = PluginNamespace::parse(namespace_text)?;
        let plugin_name = PluginName::parse(plugin_name_text)?;
        let normalized = Self::from_namespace(&namespace, &plugin_name);
        if normalized.as_str() != value {
            return Err(invalid("plugin id is not normalized"));
        }
        Ok(normalized)
    }

    /// 由来源标识与插件名拼出规范化插件标识（无开发者云身份的普通插件）。
    pub fn from_parts(source: &SourceId, plugin_name: &PluginName) -> Self {
        Self::from_namespace(&PluginNamespace::Source(source.clone()), plugin_name)
    }

    /// 由开发者云身份与插件名拼出规范化插件标识（有云身份的插件）。
    pub fn from_developer_parts(developer: &DeveloperId, plugin_name: &PluginName) -> Self {
        Self::from_namespace(&PluginNamespace::Developer(developer.clone()), plugin_name)
    }

    /// 由命名空间与插件名拼出规范化插件标识。
    pub fn from_namespace(namespace: &PluginNamespace, plugin_name: &PluginName) -> Self {
        Self(format!("{}.{}", namespace.as_str(), plugin_name.as_str()))
    }

    /// 拆出并重新校验命名空间（来源或开发者云身份）。
    pub fn namespace(&self) -> anyhow::Result<PluginNamespace> {
        let Some((namespace_text, _)) = self.0.split_once('.') else {
            return Err(invalid("plugin id is missing a dot"));
        };
        PluginNamespace::parse(namespace_text)
    }

    /// 拆出插件标识中的来源部分并重新校验；开发者命名空间没有来源标识，返回参数错误。
    pub fn source(&self) -> anyhow::Result<SourceId> {
        match self.namespace()? {
            PluginNamespace::Source(source) => Ok(source),
            PluginNamespace::Developer(_) => Err(invalid(
                "plugin id uses developer namespace and has no source id",
            )),
        }
    }

    /// 若为开发者命名空间则返回开发者云身份。
    pub fn developer_id(&self) -> anyhow::Result<Option<DeveloperId>> {
        match self.namespace()? {
            PluginNamespace::Developer(developer) => Ok(Some(developer)),
            PluginNamespace::Source(_) => Ok(None),
        }
    }

    /// 是否属于开发者云身份命名空间；仅按已校验文本的前缀判断。
    pub fn is_developer(&self) -> bool {
        self.0.starts_with(DeveloperId::PREFIX)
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
