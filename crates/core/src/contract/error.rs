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
}

impl ErrorCode {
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
        }
    }
}

/// 插件侧错误载荷：可携带宿主设置页的跳转地址。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginError {
    /// 标准错误码。
    pub code: ErrorCode,
    /// 面向插件的错误说明。
    pub message: String,
    /// 引导用户处理错误的 `cogx://` 跳转地址；没有时为 null。
    pub action_url: Option<String>,
}

impl PluginError {
    pub fn new(code: ErrorCode, message: impl Into<String>, action_url: Option<String>) -> Self {
        Self {
            code,
            message: message.into(),
            action_url,
        }
    }
}

/// 宿主侧错误载荷：字段固定为 `code` 与 `message`，禁止扩展未知字段。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct HostError {
    /// 标准错误码。
    pub code: ErrorCode,
    /// 面向插件的错误说明。
    pub message: String,
}

impl HostError {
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

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::ErrorCode;
    use super::HostError;
    use super::PluginError;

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
        ];
        for (code, expected) in cases {
            assert_eq!(serde_json::to_string(&code)?, format!("\"{expected}\""));
            assert_eq!(code.as_str(), expected);
            let parsed: ErrorCode = serde_json::from_str(&format!("\"{expected}\""))?;
            assert_eq!(parsed, code);
        }
        Ok(())
    }

    // 覆盖：插件错误始终带 action_url 字段，空值为 null。
    #[test]
    fn plugin_error_keeps_action_url_field() -> anyhow::Result<()> {
        let error = PluginError::new(ErrorCode::NotFound, "file missing", None);
        let value = serde_json::to_value(&error)?;
        assert_eq!(
            value,
            serde_json::json!({
                "code": "NOT_FOUND",
                "message": "file missing",
                "action_url": null
            })
        );

        let error = PluginError::new(
            ErrorCode::PermissionDenied,
            "not allowed",
            Some("cogx://settings/open?panel=permissions".to_string()),
        );
        let value = serde_json::to_value(&error)?;
        assert_eq!(
            value,
            serde_json::json!({
                "code": "PERMISSION_DENIED",
                "message": "not allowed",
                "action_url": "cogx://settings/open?panel=permissions"
            })
        );
        let parsed: PluginError = serde_json::from_value(value)?;
        assert_eq!(parsed, error);
        Ok(())
    }

    // 覆盖：宿主错误不输出 action_url 字段。
    #[test]
    fn host_error_has_no_action_url_field() -> anyhow::Result<()> {
        let error = HostError::new(ErrorCode::Internal, "boom");
        let value = serde_json::to_value(&error)?;
        assert_eq!(
            value,
            serde_json::json!({
                "code": "INTERNAL",
                "message": "boom"
            })
        );
        let parsed: HostError = serde_json::from_value(value)?;
        assert_eq!(parsed, error);
        Ok(())
    }
}
