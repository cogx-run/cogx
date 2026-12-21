use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::CogxError;

use super::invalid;

const BASE36_ALPHABET: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";

// 判断字符是否属于 base36 小写字母表。
fn is_base36(byte: u8) -> bool {
    byte.is_ascii_digit() || byte.is_ascii_lowercase()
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

    pub(super) fn from_index(index: usize) -> anyhow::Result<Self> {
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
