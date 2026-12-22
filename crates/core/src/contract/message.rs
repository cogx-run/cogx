use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::error::HostError;
use super::identifiers::EventName;

/// 宿主发出事件时固定填写的 sender 文本。
pub const HOST_SENDER: &str = "CogX";

/// WS 请求帧：每条请求都带令牌，宿主查内存表识别身份。
#[derive(Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RequestFrame {
    /// 页面侧自增请求编号，用于匹配响应。
    pub id: u64,
    /// 线上传输用字符串；不落盘、不进日志。
    pub token: String,
    /// 方法名，例如 `storage.read`、`events.emit`。
    pub method: String,
    /// 无参调用为 `null`，有参为对象。
    pub params: Value,
}

impl fmt::Debug for RequestFrame {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RequestFrame")
            .field("id", &self.id)
            .field("token", &"***")
            .field("method", &self.method)
            .field("params", &self.params)
            .finish()
    }
}

/// 成功响应帧：`ok` 固定为 true，`result` 承载方法返回值。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResponseOkFrame {
    /// 对应的请求编号。
    pub id: u64,
    /// 固定为 true。
    pub ok: bool,
    /// 方法返回的 JSON 结果。
    pub result: Value,
}

impl ResponseOkFrame {
    /// 构造成功响应帧：`ok` 固定为 true。
    pub fn new(id: u64, result: Value) -> Self {
        Self {
            id,
            ok: true,
            result,
        }
    }
}

/// 失败响应帧：`ok` 固定为 false，`error` 为统一错误载荷。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResponseErrorFrame {
    /// 对应的请求编号。
    pub id: u64,
    /// 固定为 false。
    pub ok: bool,
    /// 错误载荷 `{ code, message }`。
    pub error: HostError,
}

impl ResponseErrorFrame {
    /// 构造失败响应帧：`ok` 固定为 false。
    pub fn new(id: u64, error: HostError) -> Self {
        Self {
            id,
            ok: false,
            error,
        }
    }
}

/// 响应帧：按 `ok` 字段区分成功响应与失败响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum ResponseFrame {
    Ok(ResponseOkFrame),
    Error(ResponseErrorFrame),
}

impl ResponseFrame {
    /// 构造成功响应帧。
    pub fn ok(id: u64, result: Value) -> Self {
        Self::Ok(ResponseOkFrame::new(id, result))
    }

    /// 构造错误响应帧。
    pub fn error(id: u64, error: HostError) -> Self {
        Self::Error(ResponseErrorFrame::new(id, error))
    }

    /// 取出响应帧对应的请求编号。
    pub fn id(&self) -> u64 {
        match self {
            Self::Ok(frame) => frame.id,
            Self::Error(frame) => frame.id,
        }
    }
}

/// 推送帧。`sender` 固定为字符串：宿主事件为 `"CogX"`，插件事件为完整插件标识。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PushFrame {
    /// 规范化后的事件名。
    pub event: EventName,
    /// 发送方：宿主为 `"CogX"`，插件为完整插件标识。
    pub sender: String,
    /// 事件携带的 JSON 数据；二进制事件时为空值。
    pub data: Value,
    /// 是否为二进制载荷事件；为 true 时数据在帧原始载荷中。
    #[serde(default)]
    pub binary: bool,
}

impl PushFrame {
    /// 把推送帧编码成统一二进制帧（头为 JSON，载荷留空或原样附带）。
    pub fn encode_frame(&self, payload: &[u8]) -> anyhow::Result<Vec<u8>> {
        let header = serde_json::to_string(self)?;
        crate::contract::frame::encode_frame(
            crate::contract::frame::FrameKind::Push,
            &header,
            payload,
        )
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::HOST_SENDER;
    use super::PushFrame;
    use super::RequestFrame;
    use super::ResponseFrame;
    use crate::contract::error::ErrorCode;
    use crate::contract::error::HostError;
    use crate::contract::identifiers::EventName;
    use serde_json::json;

    // 覆盖：请求帧字段形状、JSON 往返以及 Debug 对令牌脱敏。
    #[test]
    fn request_frame_matches_contract_shape() -> anyhow::Result<()> {
        let frame = RequestFrame {
            id: 1,
            token: "0123456789abcdef0123456789abcdef".to_string(),
            method: "storage.read".to_string(),
            params: json!({ "path": "count" }),
        };
        let debug_text = format!("{frame:?}");
        assert!(debug_text.contains("token: \"***\""));
        assert!(!debug_text.contains("0123456789abcdef"));
        assert_eq!(
            serde_json::to_value(&frame)?,
            json!({
                "id": 1,
                "token": "0123456789abcdef0123456789abcdef",
                "method": "storage.read",
                "params": { "path": "count" }
            })
        );
        let reparsed: RequestFrame = serde_json::from_value(serde_json::to_value(&frame)?)?;
        assert_eq!(reparsed, frame);

        let no_args = RequestFrame {
            id: 2,
            token: "token".to_string(),
            method: "plugin.exit".to_string(),
            params: serde_json::Value::Null,
        };
        let value = serde_json::to_value(&no_args)?;
        assert_eq!(value["params"], serde_json::Value::Null);
        Ok(())
    }

    // 覆盖：成功响应帧固定输出 id、ok、result 三个字段。
    #[test]
    fn response_ok_frame_matches_contract_shape() -> anyhow::Result<()> {
        let frame = ResponseFrame::ok(1, json!({ "content": "42" }));
        assert_eq!(
            serde_json::to_value(&frame)?,
            json!({
                "id": 1,
                "ok": true,
                "result": { "content": "42" }
            })
        );
        let reparsed: ResponseFrame = serde_json::from_value(serde_json::to_value(&frame)?)?;
        assert_eq!(reparsed, frame);
        Ok(())
    }

    // 覆盖：错误帧只带 code 与 message，不含 action_url。
    #[test]
    fn response_error_is_uniform() -> anyhow::Result<()> {
        let frame = ResponseFrame::error(
            2,
            HostError::new(ErrorCode::PermissionDenied, "not allowed"),
        );
        assert_eq!(
            serde_json::to_value(&frame)?,
            json!({
                "id": 2,
                "ok": false,
                "error": {
                    "code": "PERMISSION_DENIED",
                    "message": "not allowed"
                }
            })
        );
        let reparsed: ResponseFrame = serde_json::from_value(serde_json::to_value(&frame)?)?;
        assert_eq!(reparsed, frame);
        Ok(())
    }

    // 覆盖：宿主推送 sender 为 CogX，插件推送 sender 为完整插件标识。
    #[test]
    fn push_frame_uses_cogx_sender_for_host() -> anyhow::Result<()> {
        let frame = PushFrame {
            event: EventName::parse("visibility-change")?,
            sender: HOST_SENDER.to_string(),
            data: json!({ "visible": false }),
            binary: false,
        };
        assert_eq!(
            serde_json::to_value(&frame)?,
            json!({
                "event": "visibility-change",
                "sender": "CogX",
                "data": { "visible": false },
                "binary": false
            })
        );
        let reparsed: PushFrame = serde_json::from_value(serde_json::to_value(&frame)?)?;
        assert_eq!(reparsed, frame);

        let plugin_frame = PushFrame {
            event: EventName::parse("Focus-Done")?,
            sender: "local.my-tool".to_string(),
            data: json!({ "rounds": 4 }),
            binary: false,
        };
        let value = serde_json::to_value(&plugin_frame)?;
        assert_eq!(value["event"], "focus-done");
        assert_eq!(value["sender"], "local.my-tool");
        Ok(())
    }
}
