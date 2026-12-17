use thiserror::Error;

use crate::contract::ErrorCode;

/// 标准错误结构，跨 crate 统一语义。
#[derive(Debug, Error)]
#[error("{message}")]
pub struct CogxError {
    pub code: ErrorCode,
    pub message: String,
}

impl CogxError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn code(&self) -> ErrorCode {
        self.code
    }
}

impl From<std::io::Error> for CogxError {
    fn from(error: std::io::Error) -> Self {
        Self::new(ErrorCode::Internal, error.to_string())
    }
}
