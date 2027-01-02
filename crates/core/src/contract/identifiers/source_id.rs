use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::validation::is_lower_hex_32;

use super::DeveloperId;
use super::invalid;
use super::is_reserved_keyword;
use super::is_valid_label;

/// 插件来源标识：保留内置、精品、Steam、社区、网络、挂载与本地来源。
///
/// 来源名是工坊源系统的保留字，解析层只校验命名规则，不按是否启用拦截；
/// 当前实际产出插件的来源为 `built-in`、`local` 与 `mount-<32hex>`。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct SourceId(String);

impl SourceId {
    /// 随客户端打包的内置插件来源。
    pub const BUILT_IN: &str = "built-in";
    /// 精品源保留标识。
    pub const OFFICIAL: &str = "official";
    /// Steam 创意工坊与 DLC 保留标识。
    pub const STEAM: &str = "steam";
    /// 社区源保留标识。
    pub const COGX_RUN: &str = "cogx-run";
    /// 工作区私有插件来源。
    pub const LOCAL: &str = "local";
    /// 挂载源前缀。
    pub const MOUNT_PREFIX: &str = "mount-";
    /// 网络源前缀。
    pub const NET_PREFIX: &str = "net-";
    /// 挂载源标识总长度：`mount-` 加 32 位小写十六进制；作为域名标签需满足 ≤63 字节上限。
    pub const MOUNT_LEN: usize = 38;
    /// 网络源标识总长度：`net-` 加 32 位小写十六进制。
    pub const NET_LEN: usize = 36;
    /// GitHub 源前缀。
    pub const GITHUB_PREFIX: &str = "github-";
    /// GitHub 源标识总长度：`github-` 加 32 位小写十六进制。
    pub const GITHUB_LEN: usize = 39;
    /// 未来注册短源 ID 的最大长度。
    pub const SHORT_MAX_LEN: usize = 32;

    /// 解析来源标识：接受固定保留来源与 `net-<32hex>`、`mount-<32hex>`。
    ///
    /// 思路：先比对五个固定保留名，再按长度、前缀与 32 位小写十六进制校验哈希来源。
    /// `cog-` 前缀属于开发者云身份命名空间，来源标识一律拒绝；
    /// 未来注册的短源 ID 需走注册校验（`validate_short_registered`），当前解析器不接受未注册短名。
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        if value == Self::BUILT_IN
            || value == Self::OFFICIAL
            || value == Self::STEAM
            || value == Self::COGX_RUN
            || value == Self::LOCAL
        {
            return Ok(Self(value.to_string()));
        }
        if value.starts_with(DeveloperId::PREFIX) {
            return Err(invalid(format!(
                "source id must not start with reserved developer prefix cog-: {value}"
            )));
        }
        if value.len() == Self::MOUNT_LEN
            && let Some(hash) = value.strip_prefix(Self::MOUNT_PREFIX)
            && is_lower_hex_32(hash)
        {
            return Ok(Self(value.to_string()));
        }
        if value.len() == Self::NET_LEN
            && let Some(hash) = value.strip_prefix(Self::NET_PREFIX)
            && is_lower_hex_32(hash)
        {
            return Ok(Self(value.to_string()));
        }
        if value.len() == Self::GITHUB_LEN
            && let Some(hash) = value.strip_prefix(Self::GITHUB_PREFIX)
            && is_lower_hex_32(hash)
        {
            return Ok(Self(value.to_string()));
        }
        Err(invalid(format!(
            "source id is invalid: {value}; expected built-in, official, steam, cogx-run, local, net-<32hex>, mount-<32hex> or github-<32hex>"
        )))
    }

    /// 随客户端打包的只读内置插件来源。
    pub fn built_in() -> Self {
        Self(Self::BUILT_IN.to_string())
    }

    /// 工作区私有插件来源。
    pub fn local() -> Self {
        Self(Self::LOCAL.to_string())
    }

    /// 判断是否为内置插件来源。
    pub fn is_built_in(&self) -> bool {
        self.0 == Self::BUILT_IN
    }

    /// 判断是否为工作区私有来源。
    pub fn is_local(&self) -> bool {
        self.0 == Self::LOCAL
    }

    /// 判断是否为挂载源标识。
    pub fn is_mount(&self) -> bool {
        self.0.starts_with(Self::MOUNT_PREFIX)
    }

    /// 判断是否为 GitHub 源标识。
    pub fn is_github(&self) -> bool {
        self.0.starts_with(Self::GITHUB_PREFIX)
    }

    /// 校验未来通过开发者云身份注册的短源 ID：单段小写标签、长度上限、禁止保留词与 `cog-` 前缀。
    ///
    /// 注册通道未开放前只提供格式校验，不进入 `SourceId::parse`，避免未注册短名被当作合法来源。
    pub fn validate_short_registered(value: &str) -> anyhow::Result<()> {
        if value.starts_with(DeveloperId::PREFIX) {
            return Err(invalid(format!(
                "short source id must not start with reserved developer prefix cog-: {value}"
            )));
        }
        if value.is_empty() || value.len() > Self::SHORT_MAX_LEN {
            return Err(invalid(format!(
                "short source id must be 1-{} characters, got {}",
                Self::SHORT_MAX_LEN,
                value.len()
            )));
        }
        if !is_valid_label(value) {
            return Err(invalid(
                "short source id must contain only lowercase letters, digits and hyphens, and start and end with a letter or digit",
            ));
        }
        if is_reserved_keyword(value) {
            return Err(invalid(format!("short source id is reserved: {value}")));
        }
        Ok(())
    }

    /// 返回来源标识的原始字符串。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

// 共享十六进制校验来自 core validation 模块，避免多处规则漂移。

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
