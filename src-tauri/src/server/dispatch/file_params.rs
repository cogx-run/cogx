//! storage 与 workspace 共用的文件 API 入参解析：路径、读写类型与二进制载荷校验。

use cogx_core::CogxError;
use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
struct PathParams {
    path: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ReadParams {
    path: String,
    #[serde(default)]
    response_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct WriteParams {
    path: String,
    #[serde(default)]
    content_type: Option<String>,
    #[serde(default)]
    content: Option<String>,
}

/// 读取类入参：已确认的路径与是否要求二进制原始载荷。
pub(super) struct ReadRequest {
    /// 已通过参数解析的插件相对路径。
    pub path: String,
    /// 是否要求原始字节走二进制载荷。
    pub binary: bool,
}

/// 写入内容来源：文本从 `params.content` 取出，二进制直接使用请求原始载荷。
pub(super) enum WriteContent {
    /// 文本内容。
    Text(String),
    /// 二进制原始载荷。
    Binary,
}

/// 写入类入参：已确认的路径与内容来源。
pub(super) struct WriteRequest {
    /// 已通过参数解析的插件相对路径。
    pub path: String,
    /// 写入内容的来源：文本或二进制载荷。
    pub content: WriteContent,
}

/// 解析路径类方法（list/delete）入参。
pub(super) fn parse_path_request(method: &str, params: Value) -> anyhow::Result<String> {
    let parsed: PathParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid {method} params: {error}"))
    })?;
    Ok(parsed.path)
}

/// 解析 read 方法入参：response_type 仅允许 `text`（默认）或 `binary`。
pub(super) fn parse_read_request(method: &str, params: Value) -> anyhow::Result<ReadRequest> {
    let parsed: ReadParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid {method} params: {error}"))
    })?;
    let response_type = parsed.response_type.as_deref().unwrap_or("text");
    let binary = match response_type {
        "text" => false,
        "binary" => true,
        other => {
            return Err(CogxError::invalid_argument(format!(
                "unsupported {method} response_type: {other}"
            ))
            .into());
        }
    };
    Ok(ReadRequest {
        path: parsed.path,
        binary,
    })
}

/// 解析 write 方法入参，并校验文本/二进制载荷互斥规则。
pub(super) fn parse_write_request(
    method: &str,
    params: Value,
    payload: &[u8],
) -> anyhow::Result<WriteRequest> {
    let parsed: WriteParams = serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid {method} params: {error}"))
    })?;
    let content_type = parsed.content_type.as_deref().unwrap_or("text");
    match content_type {
        "binary" => {
            if parsed.content.is_some() {
                return Err(CogxError::invalid_argument(format!(
                    "{method} binary content must use binary payload"
                ))
                .into());
            }
            Ok(WriteRequest {
                path: parsed.path,
                content: WriteContent::Binary,
            })
        }
        "text" => {
            if !payload.is_empty() {
                return Err(CogxError::invalid_argument(format!(
                    "{method} text content must not carry binary payload"
                ))
                .into());
            }
            let Some(content) = parsed.content else {
                return Err(
                    CogxError::invalid_argument(format!("{method} requires content")).into(),
                );
            };
            Ok(WriteRequest {
                path: parsed.path,
                content: WriteContent::Text(content),
            })
        }
        other => Err(CogxError::invalid_argument(format!(
            "unsupported {method} content_type: {other}"
        ))
        .into()),
    }
}
