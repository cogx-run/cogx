use thiserror::Error;

use crate::contract::ErrorCode;
use crate::contract::HostError;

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

/// INTERNAL 错误对外统一文案：不向 UI 与插件暴露磁盘路径等实现细节，详细原因只进日志。
pub const INTERNAL_ERROR_MESSAGE: &str = "internal error; see host logs";

/// 把任意内部错误拆成「对外错误载荷 + 日志细节」。
///
/// - `CogxError`：错误码原样保留；非 INTERNAL 沿用原消息，INTERNAL 换成固定摘要。
/// - 未知 `anyhow` 错误：归 INTERNAL，消息同样是固定摘要。
///
/// 返回的细节是完整错误链，只给调用方写日志；对外载荷才回传给 UI 或插件。
pub fn host_error_with_detail(error: anyhow::Error) -> (HostError, String) {
    let detail = format!("{error:#}");
    match error.downcast::<CogxError>() {
        Ok(cogx) => {
            let message = if cogx.code == ErrorCode::Internal {
                INTERNAL_ERROR_MESSAGE.to_string()
            } else {
                cogx.message
            };
            (HostError::new(cogx.code, message), detail)
        }
        Err(_) => (
            HostError::new(ErrorCode::Internal, INTERNAL_ERROR_MESSAGE),
            detail,
        ),
    }
}

/// 把任意内部错误收口成宿主错误结构：CogxError 保留错误码与安全消息，未知错误归 INTERNAL。
///
/// 只需对外响应时用它；需要同时记录细节日志时用 `host_error_with_detail`。
pub fn host_error_from(error: anyhow::Error) -> HostError {
    host_error_with_detail(error).0
}
