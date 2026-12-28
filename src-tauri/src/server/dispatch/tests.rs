// 分发层错误映射与注册表一致性的单元测试。

use super::log_level_for_error;
use super::table::DISPATCHED_PLUGIN_METHODS;
use super::wallpaper_blocked_output;
use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PLUGIN_METHODS;
use cogx_core::host_error_from;

// 覆盖：壁纸镜像写保护只拦截写入与副作用方法，读取、订阅、定时器与 fetch 保持放行。
#[test]
fn wallpaper_write_gate_blocks_only_side_effects() {
    for method in [
        "storage.write",
        "workspace.write",
        "events.emit",
        "notify",
        "plugin.run",
    ] {
        assert!(
            wallpaper_blocked_output(method).is_some(),
            "{method} should be blocked"
        );
    }
    let confirm = wallpaper_blocked_output("confirm").expect("confirm should be blocked");
    assert_eq!(confirm.result, serde_json::json!({ "confirmed": false }));
    let storage =
        wallpaper_blocked_output("storage.write").expect("storage.write should be blocked");
    assert_eq!(storage.result, serde_json::json!({ "ok": true }));
    for method in [
        "storage.read",
        "storage.list",
        "storage.usage",
        "workspace.read",
        "events.on",
        "events.off",
        "timer.every",
        "fetch",
        "internal.ready",
        "internal.page_ready",
    ] {
        assert!(
            wallpaper_blocked_output(method).is_none(),
            "{method} should stay allowed"
        );
    }
}

// 覆盖：分发层登记的方法名与插件注册表完全一致，新增或删除方法时两边不会漏改。
#[test]
fn dispatch_list_matches_registry() {
    let mut registry: Vec<&str> = PLUGIN_METHODS.iter().map(|item| item.name).collect();
    let mut dispatched: Vec<&str> = DISPATCHED_PLUGIN_METHODS.to_vec();
    registry.sort_unstable();
    dispatched.sort_unstable();
    assert_eq!(dispatched, registry);
}

// 覆盖：CogxError 的错误码与消息原样映射，错误载荷不再携带跳转地址。
#[test]
fn host_error_from_preserves_cogx_error_code_and_message() {
    let error: anyhow::Error = CogxError::new(ErrorCode::NotFound, "missing target").into();
    let mapped = host_error_from(error);
    assert_eq!(mapped.code, ErrorCode::NotFound);
    assert_eq!(mapped.message, "missing target");
}

// 覆盖：未知 anyhow 错误统一收口为 INTERNAL。
#[test]
fn host_error_from_maps_unknown_error_to_internal() {
    let error = anyhow::anyhow!("unexpected failure");
    let mapped = host_error_from(error);
    assert_eq!(mapped.code, ErrorCode::Internal);
    assert_eq!(mapped.message, "unexpected failure");
}

// 覆盖：INVALID_ARGUMENT 分类在映射后保持不变。
#[test]
fn host_error_from_maps_invalid_argument() {
    let error: anyhow::Error = CogxError::new(ErrorCode::InvalidArgument, "bad params").into();
    let mapped = host_error_from(error);
    assert_eq!(mapped.code, ErrorCode::InvalidArgument);
    assert_eq!(mapped.message, "bad params");
}

// 覆盖：日志级别按错误码区分，调用方拒绝记 warn，系统与环境故障记 error。
#[test]
fn log_level_maps_client_errors_to_warn_and_system_errors_to_error() {
    for code in [
        ErrorCode::PermissionDenied,
        ErrorCode::NotFound,
        ErrorCode::InvalidArgument,
        ErrorCode::NotSupported,
        ErrorCode::TooLarge,
        ErrorCode::TooMany,
        ErrorCode::RateLimited,
    ] {
        assert_eq!(log_level_for_error(code), "warn", "code={code:?}");
    }
    for code in [
        ErrorCode::Disconnected,
        ErrorCode::Timeout,
        ErrorCode::NetworkError,
        ErrorCode::Internal,
    ] {
        assert_eq!(log_level_for_error(code), "error", "code={code:?}");
    }
}
