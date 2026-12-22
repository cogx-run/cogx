//! 推送帧编码：把事件名、数据与可选原始载荷编码成宿主/插件共用的二进制推送帧。

use cogx_core::contract::EventName;
use cogx_core::contract::HOST_SENDER;
use cogx_core::contract::PushFrame;
use serde_json::Value;

/// 按事件名编码一条宿主推送帧；事件名非法或编码失败返回错误。
pub(crate) fn encode_push(
    event: &EventName,
    data: Value,
    binary: bool,
    payload: &[u8],
) -> anyhow::Result<Vec<u8>> {
    encode_push_with_sender(HOST_SENDER, event, data, binary, payload)
}

/// 按发送方与事件名编码一条推送帧；插件事件传插件标识，宿主事件传 `CogX`。
pub(crate) fn encode_push_with_sender(
    sender: &str,
    event: &EventName,
    data: Value,
    binary: bool,
    payload: &[u8],
) -> anyhow::Result<Vec<u8>> {
    let frame = PushFrame {
        event: event.clone(),
        sender: sender.to_string(),
        data,
        binary,
    };
    frame.encode_frame(payload)
}
