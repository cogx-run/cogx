use serde::{Deserialize, Serialize};
use ts_rs::TS;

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginError {
    pub code: ErrorCode,
    pub message: String,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct HostError {
    pub code: ErrorCode,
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

#[cfg(test)]
mod tests {
    use super::ErrorCode;
    use super::HostError;
    use super::PluginError;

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
            let parsed: ErrorCode = serde_json::from_str(&format!("\"{expected}\""))?;
            assert_eq!(parsed, code);
        }
        Ok(())
    }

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
