use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::error::HostError;
use super::error::PluginError;
use super::identifiers::EventName;
use super::identifiers::PluginId;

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

/// 失败响应帧：`ok` 固定为 false，`error` 区分宿主错误与插件错误。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResponseErrorFrame {
    /// 对应的请求编号。
    pub id: u64,
    /// 固定为 false。
    pub ok: bool,
    /// 宿主错误或插件错误载荷。
    pub error: WsErrorPayload,
}

impl ResponseErrorFrame {
    /// 构造失败响应帧：`ok` 固定为 false。
    pub fn new(id: u64, error: WsErrorPayload) -> Self {
        Self {
            id,
            ok: false,
            error,
        }
    }
}

/// 插件错误带 `action_url`，宿主错误只有 `code` 与 `message`。
/// Host 放前面并配合 `deny_unknown_fields`，反序列化时才能区分两者。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum WsErrorPayload {
    Host(HostError),
    Plugin(PluginError),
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

    /// 构造插件错误响应帧，携带 `action_url` 字段。
    pub fn plugin_error(id: u64, error: PluginError) -> Self {
        Self::Error(ResponseErrorFrame::new(id, WsErrorPayload::Plugin(error)))
    }

    /// 构造宿主错误响应帧，只有 `code` 与 `message`。
    pub fn host_error(id: u64, error: HostError) -> Self {
        Self::Error(ResponseErrorFrame::new(id, WsErrorPayload::Host(error)))
    }
}

/// 推送帧。`sender` 为 `None` 时序列化为 `null`，表示宿主发出。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PushFrame {
    /// 规范化后的事件名。
    pub event: EventName,
    /// 发送方插件标识；宿主推送为 None。
    pub sender: Option<PluginId>,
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
    use super::PushFrame;
    use super::RequestFrame;
    use super::ResponseErrorFrame;
    use super::ResponseFrame;
    use super::WsErrorPayload;
    use crate::contract::error::ErrorCode;
    use crate::contract::error::HostError;
    use crate::contract::error::PluginError;
    use crate::contract::identifiers::EventName;
    use crate::contract::identifiers::PluginId;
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

    // 覆盖：插件错误带 action_url、宿主错误不带，二者靠字段形状区分。
    #[test]
    fn response_error_distinguishes_plugin_and_host() -> anyhow::Result<()> {
        let plugin = ResponseFrame::plugin_error(
            2,
            PluginError::new(ErrorCode::PermissionDenied, "not allowed", None),
        );
        assert_eq!(
            serde_json::to_value(&plugin)?,
            json!({
                "id": 2,
                "ok": false,
                "error": {
                    "code": "PERMISSION_DENIED",
                    "message": "not allowed",
                    "action_url": null
                }
            })
        );
        let reparsed: ResponseFrame = serde_json::from_value(serde_json::to_value(&plugin)?)?;
        assert_eq!(reparsed, plugin);

        let host = ResponseFrame::host_error(3, HostError::new(ErrorCode::Internal, "boom"));
        assert_eq!(
            serde_json::to_value(&host)?,
            json!({
                "id": 3,
                "ok": false,
                "error": {
                    "code": "INTERNAL",
                    "message": "boom"
                }
            })
        );
        let reparsed: ResponseFrame = serde_json::from_value(serde_json::to_value(&host)?)?;
        assert_eq!(reparsed, host);
        Ok(())
    }

    // 覆盖：错误响应构造器强制把 ok 置为 false。
    #[test]
    fn response_error_frame_constructor_sets_ok_false() {
        let frame = ResponseErrorFrame::new(
            1,
            WsErrorPayload::Host(HostError::new(ErrorCode::Timeout, "slow")),
        );
        assert!(!frame.ok);
    }

    // 覆盖：宿主推送 sender 为 null，插件推送为插件标识且事件名小写。
    #[test]
    fn push_frame_uses_null_sender_for_host() -> anyhow::Result<()> {
        let frame = PushFrame {
            event: EventName::parse("show")?,
            sender: None,
            data: json!({ "cause": "dock-switch" }),
            binary: false,
        };
        assert_eq!(
            serde_json::to_value(&frame)?,
            json!({
                "event": "show",
                "sender": null,
                "data": { "cause": "dock-switch" },
                "binary": false
            })
        );
        let reparsed: PushFrame = serde_json::from_value(serde_json::to_value(&frame)?)?;
        assert_eq!(reparsed, frame);

        let plugin_frame = PushFrame {
            event: EventName::parse("Focus-Done")?,
            sender: Some(PluginId::parse("local.my-tool")?),
            data: json!({ "rounds": 4 }),
            binary: false,
        };
        let value = serde_json::to_value(&plugin_frame)?;
        assert_eq!(value["event"], "focus-done");
        assert_eq!(value["sender"], "local.my-tool");
        Ok(())
    }
}
