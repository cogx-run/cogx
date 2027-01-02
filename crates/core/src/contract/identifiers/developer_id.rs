use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::invalid;
use super::is_reserved_keyword;
use super::is_valid_label;

/// 开发者云身份：由 CogX 官方服务注册签发的全局唯一 `cog-<slug>` 标识。
///
/// 前缀 `cog-` 固定保留给开发者命名空间，来源标识不得使用该前缀；
/// slug 遵循 RFC 1123 子集且禁止命中保留词。云服务未上线前只做本地格式与保留词校验。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct DeveloperId(String);

impl DeveloperId {
    /// 开发者命名空间保留前缀。
    pub const PREFIX: &str = "cog-";
    /// slug 最小长度。
    pub const SLUG_MIN_LEN: usize = 2;
    /// slug 最大长度，保证 `cog-<slug>` 作为域名标签与目录名都足够短。
    pub const SLUG_MAX_LEN: usize = 24;
    /// 完整开发者云身份最大长度：前缀加 slug。
    pub const MAX_LEN: usize = Self::PREFIX.len() + Self::SLUG_MAX_LEN;

    /// 解析 `cog-<slug>`：校验前缀、slug 长度与标签规则，并拦截保留词。
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        let Some(slug) = value.strip_prefix(Self::PREFIX) else {
            return Err(invalid(
                "developer id must start with the reserved prefix cog-",
            ));
        };
        if slug.len() < Self::SLUG_MIN_LEN || slug.len() > Self::SLUG_MAX_LEN {
            return Err(invalid(format!(
                "developer id slug must be {}-{} characters, got {}",
                Self::SLUG_MIN_LEN,
                Self::SLUG_MAX_LEN,
                slug.len()
            )));
        }
        if !is_valid_label(slug) {
            return Err(invalid(
                "developer id slug must contain only lowercase letters, digits and hyphens, and start and end with a letter or digit",
            ));
        }
        if is_reserved_keyword(slug) {
            return Err(invalid(format!("developer id slug is reserved: {slug}")));
        }
        Ok(Self(value.to_string()))
    }

    /// 返回完整开发者云身份字符串 `cog-<slug>`。
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// 去掉 `cog-` 前缀后的 slug。
    pub fn slug(&self) -> &str {
        &self.0[Self::PREFIX.len()..]
    }
}

impl fmt::Display for DeveloperId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for DeveloperId {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<String> for DeveloperId {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<DeveloperId> for String {
    fn from(value: DeveloperId) -> Self {
        value.0
    }
}
