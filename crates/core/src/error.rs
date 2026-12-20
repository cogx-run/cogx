use thiserror::Error;

use crate::contract::ErrorCode;

/// 标准错误结构，跨 crate 统一语义。
#[derive(Debug, Error)]
#[error("{message}")]
pub struct CogxError {
    /// 标准错误码。
    pub code: ErrorCode,
    /// 面向调用方的错误说明。
    pub message: String,
}

impl CogxError {
    /// 按错误码与说明构造标准错误。
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// 参数非法：路径越界、非法字符、保留名、删根等。
    pub fn invalid_argument(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidArgument, message)
    }

    /// 目标不存在或路径失效。
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    /// 宿主内部失败。
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }

    /// 单次体积或配额超限。
    pub fn too_large(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::TooLarge, message)
    }

    /// 读取标准错误码，供跨层映射协议响应与日志字段。
    pub fn code(&self) -> ErrorCode {
        self.code
    }
}

impl From<std::io::Error> for CogxError {
    fn from(error: std::io::Error) -> Self {
        Self::new(ErrorCode::Internal, error.to_string())
    }
}
