use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 跨端统一错误码，序列化为 SCREAMING_SNAKE_CASE 文本。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[ts(export)]
pub enum ErrorCode {
    PermissionDenied,
    NotFound,
    InvalidArgument,
    NotSupported,
    TooLarge,
    TooMany,
    RateLimited,
    Disconnected,
    Timeout,
    NetworkError,
    Internal,
    /// 快捷键组合键格式无效（空、超长、未知键或修饰键、重复修饰键）。
    ShortcutInvalid,
    /// 快捷键缺少必需的修饰键（应用内可用功能键代替）。
    ShortcutModifierRequired,
    /// 快捷键命中系统保留组合。
    ShortcutReserved,
    /// 同一组内组合键重复绑定。
    ShortcutDuplicate,
    /// 快捷键事件为空、未知或当前不可用。
    ShortcutEventInvalid,
    /// 快捷键绑定行数或每行事件数超过上限。
    ShortcutLimitExceeded,
}

impl ErrorCode {
    /// 按错误性质映射日志级别：调用方/业务拒绝记 warn，系统与环境故障记 error。
    pub fn log_level(&self) -> &'static str {
        match self {
            Self::PermissionDenied
            | Self::NotFound
            | Self::InvalidArgument
            | Self::NotSupported
            | Self::TooLarge
            | Self::TooMany
            | Self::RateLimited
            | Self::ShortcutInvalid
            | Self::ShortcutModifierRequired
            | Self::ShortcutReserved
            | Self::ShortcutDuplicate
            | Self::ShortcutEventInvalid
            | Self::ShortcutLimitExceeded => "warn",
            Self::Disconnected | Self::Timeout | Self::NetworkError | Self::Internal => "error",
        }
    }

    /// 错误码的稳定文本名（SCREAMING_SNAKE_CASE），用于日志字段与界面按码映射。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PermissionDenied => "PERMISSION_DENIED",
            Self::NotFound => "NOT_FOUND",
            Self::InvalidArgument => "INVALID_ARGUMENT",
            Self::NotSupported => "NOT_SUPPORTED",
            Self::TooLarge => "TOO_LARGE",
            Self::TooMany => "TOO_MANY",
            Self::RateLimited => "RATE_LIMITED",
            Self::Disconnected => "DISCONNECTED",
            Self::Timeout => "TIMEOUT",
            Self::NetworkError => "NETWORK_ERROR",
            Self::Internal => "INTERNAL",
            Self::ShortcutInvalid => "SHORTCUT_INVALID",
            Self::ShortcutModifierRequired => "SHORTCUT_MODIFIER_REQUIRED",
            Self::ShortcutReserved => "SHORTCUT_RESERVED",
            Self::ShortcutDuplicate => "SHORTCUT_DUPLICATE",
            Self::ShortcutEventInvalid => "SHORTCUT_EVENT_INVALID",
            Self::ShortcutLimitExceeded => "SHORTCUT_LIMIT_EXCEEDED",
        }
    }
}

/// 统一错误载荷：插件与宿主共用 `{ code, message }` 两字段，不再携带跳转地址。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct HostError {
    /// 标准错误码。
    pub code: ErrorCode,
    /// 面向调用方的错误说明。
    pub message: String,
}

impl HostError {
    /// 构造错误载荷（只有 `code` 与 `message`）。
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::ErrorCode;
    use super::HostError;

    // 覆盖：每个错误码的序列化名称与反序列化一一对应。
    #[test]
    fn error_code_serializes_to_expected_names() -> anyhow::Result<()> {
        let cases = [
            (ErrorCode::PermissionDenied, "PERMISSION_DENIED"),
            (ErrorCode::NotFound, "NOT_FOUND"),
            (ErrorCode::InvalidArgument, "INVALID_ARGUMENT"),
            (ErrorCode::NotSupported, "NOT_SUPPORTED"),
            (ErrorCode::TooLarge, "TOO_LARGE"),
            (ErrorCode::TooMany, "TOO_MANY"),
            (ErrorCode::RateLimited, "RATE_LIMITED"),
            (ErrorCode::Disconnected, "DISCONNECTED"),
            (ErrorCode::Timeout, "TIMEOUT"),
            (ErrorCode::NetworkError, "NETWORK_ERROR"),
            (ErrorCode::Internal, "INTERNAL"),
            (ErrorCode::ShortcutInvalid, "SHORTCUT_INVALID"),
            (
                ErrorCode::ShortcutModifierRequired,
                "SHORTCUT_MODIFIER_REQUIRED",
            ),
            (ErrorCode::ShortcutReserved, "SHORTCUT_RESERVED"),
            (ErrorCode::ShortcutDuplicate, "SHORTCUT_DUPLICATE"),
            (ErrorCode::ShortcutEventInvalid, "SHORTCUT_EVENT_INVALID"),
            (ErrorCode::ShortcutLimitExceeded, "SHORTCUT_LIMIT_EXCEEDED"),
        ];
        for (code, expected) in cases {
            assert_eq!(serde_json::to_string(&code)?, format!("\"{expected}\""));
            assert_eq!(code.as_str(), expected);
            let parsed: ErrorCode = serde_json::from_str(&format!("\"{expected}\""))?;
            assert_eq!(parsed, code);
        }
        Ok(())
    }

    // 覆盖：错误载荷只有 code 与 message，不接受 action_url 等多余字段。
    #[test]
    fn error_payload_contains_code_and_message_only() -> anyhow::Result<()> {
        let error = HostError::new(ErrorCode::PermissionDenied, "not allowed");
        let value = serde_json::to_value(&error)?;
        assert_eq!(
            value,
            serde_json::json!({
                "code": "PERMISSION_DENIED",
                "message": "not allowed"
            })
        );
        let parsed: HostError = serde_json::from_value(value)?;
        assert_eq!(parsed, error);
        let rejected = serde_json::from_str::<HostError>(
            r#"{"code":"PERMISSION_DENIED","message":"x","action_url":null}"#,
        );
        assert!(rejected.is_err());
        Ok(())
    }
}
