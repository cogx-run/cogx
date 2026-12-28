//! 内存令牌：系统安全随机生成的 32 位十六进制字符串，Debug 固定脱敏。

use std::fmt;

use crate::error::CogxError;

/// 令牌随机字节数：16 字节生成 32 位十六进制字符串。
const TOKEN_BYTES: usize = 16;
const TOKEN_HEX_LEN: usize = 32;
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// 令牌。
///
/// 只在内存中流转，不实现序列化；`Debug` 固定脱敏，避免误进日志。
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Token(String);

impl Token {
    /// 用系统安全随机源生成 32 位小写十六进制令牌。
    pub fn generate() -> anyhow::Result<Self> {
        let mut bytes = [0u8; TOKEN_BYTES];
        // 使用系统安全随机源；失败直接当内部错误上抛，不降级。
        getrandom::fill(&mut bytes).map_err(|error| {
            CogxError::internal(format!("failed to read system random source: {error}"))
        })?;
        Ok(Self::from_bytes(&bytes))
    }

    /// 解析 32 位小写十六进制令牌文本；长度或字符不合规一律参数错误。
    pub fn parse(value: &str) -> anyhow::Result<Self> {
        if !crate::validation::is_lower_hex_32(value) {
            return Err(
                CogxError::invalid_argument("token must be 32 lowercase hex characters").into(),
            );
        }
        Ok(Self(value.to_string()))
    }

    fn from_bytes(bytes: &[u8]) -> Self {
        let mut output = String::with_capacity(TOKEN_HEX_LEN);
        for byte in bytes {
            output.push(HEX_DIGITS[(byte >> 4) as usize] as char);
            output.push(HEX_DIGITS[(byte & 0x0f) as usize] as char);
        }
        Self(output)
    }

    /// 令牌文本，用于引导数据注入与日志脱敏前的内部拼接。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Token(***)")
    }
}
