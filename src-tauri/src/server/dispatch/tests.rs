use super::plugin_error_from;
use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;

#[test]
fn plugin_error_from_preserves_cogx_error_code_and_message() {
    let error: anyhow::Error = CogxError::new(ErrorCode::NotFound, "missing target").into();
    let mapped = plugin_error_from(error);
    assert_eq!(mapped.code, ErrorCode::NotFound);
    assert_eq!(mapped.message, "missing target");
    assert_eq!(mapped.action_url, None);
}

#[test]
fn plugin_error_from_maps_unknown_error_to_internal() {
    let error = anyhow::anyhow!("unexpected failure");
    let mapped = plugin_error_from(error);
    assert_eq!(mapped.code, ErrorCode::Internal);
    assert_eq!(mapped.message, "unexpected failure");
    assert_eq!(mapped.action_url, None);
}

#[test]
fn plugin_error_from_maps_invalid_argument() {
    let error: anyhow::Error = CogxError::new(ErrorCode::InvalidArgument, "bad params").into();
    let mapped = plugin_error_from(error);
    assert_eq!(mapped.code, ErrorCode::InvalidArgument);
    assert_eq!(mapped.message, "bad params");
}
