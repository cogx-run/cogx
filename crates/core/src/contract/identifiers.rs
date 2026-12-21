use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::CogxError;
use crate::validation::is_lower_hex_32;

const BASE36_ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

// 构造统一的参数错误，减少各解析函数的重复写法。
fn invalid(message: impl Into<String>) -> anyhow::Error {
    CogxError::invalid_argument(message).into()
}

fn is_lower_alnum(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}

// 判断字符是否属于 base36 小写字母表。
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

/// 工作区短 ID：固定 4 个字符，格式为 `w-` 加两位小写 base36。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(try_from = "String")]
#[ts(export)]
pub struct WorkspaceId(String);

impl WorkspaceId {
    /// 工作区短 ID 固定前缀。
    pub const PREFIX: &str = "w-";
    /// 工作区短 ID 总长度：前缀加两位 base36。
    pub const LENGTH: usize = 4;
    /// 可用短 ID 总数：36 × 36。
    pub const POOL_SIZE: usize = 36 * 36;

    /// 校验固定前缀与两位 base36 后缀。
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

    /// 返回工作区短 ID 的原始字符串。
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

    /// 解析来源标识：接受固定保留来源与 `net-<32hex>`、`mount-<32hex>`。
    ///
    /// 思路：先比对五个固定保留名，再按长度、前缀与 32 位小写十六进制校验哈希来源。
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        if value == Self::BUILT_IN
            || value == Self::OFFICIAL
            || value == Self::STEAM
            || value == Self::COGX_RUN
            || value == Self::LOCAL
        {
            return Ok(Self(value.to_string()));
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
        Err(invalid(format!(
            "source id is invalid: {value}; expected built-in, official, steam, cogx-run, local, net-<32hex> or mount-<32hex>"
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

/// 插件运行形态：停靠 Dock 或独立 Solo 窗口。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PluginMode {
    #[default]
    Dock,
    Solo,
}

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
        "visibility-change",
        "config-change",
        "instance-change",
        "notify-click",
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

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
