// 分发层错误映射的单元测试。

use super::plugin_error_from;
use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;

// 覆盖：CogxError 的错误码与消息原样映射，action_url 保持为空。
#[test]
fn plugin_error_from_preserves_cogx_error_code_and_message() {
    let error: anyhow::Error = CogxError::new(ErrorCode::NotFound, "missing target").into();
    let mapped = plugin_error_from(error);
    assert_eq!(mapped.code, ErrorCode::NotFound);
    assert_eq!(mapped.message, "missing target");
    assert_eq!(mapped.action_url, None);
}

// 覆盖：未知 anyhow 错误统一收口为 INTERNAL。
#[test]
fn plugin_error_from_maps_unknown_error_to_internal() {
    let error = anyhow::anyhow!("unexpected failure");
    let mapped = plugin_error_from(error);
    assert_eq!(mapped.code, ErrorCode::Internal);
    assert_eq!(mapped.message, "unexpected failure");
    assert_eq!(mapped.action_url, None);
}

// 覆盖：INVALID_ARGUMENT 分类在映射后保持不变。
#[test]
fn plugin_error_from_maps_invalid_argument() {
    let error: anyhow::Error = CogxError::new(ErrorCode::InvalidArgument, "bad params").into();
    let mapped = plugin_error_from(error);
    assert_eq!(mapped.code, ErrorCode::InvalidArgument);
    assert_eq!(mapped.message, "bad params");
}
