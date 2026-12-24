use cogx_core::contract::ErrorCode;
use cogx_core::contract::PermissionKind;
use cogx_core::contract::plugin_method;
use cogx_core::identity::TokenIdentity;
use serde_json::Value;

use crate::state::ServerState;

// 把请求方法名归一化成审计 event：注册表登记为公开审计的方法记方法名，其余一律记 unknown。
pub(super) fn audit_event_for_method(method: &str) -> &str {
    match plugin_method(method) {
        Some(spec) if spec.audit => spec.name,
        _ => "unknown",
    }
}

// 每条经宿主分发的插件 API 调用都写审计日志：成功与失败都记录，路径只保留文件名。
pub(super) fn log_api_audit(
    state: &ServerState,
    identity: &TokenIdentity,
    method: &str,
    result: &str,
    authorization: &str,
    target: &str,
    error: Option<(ErrorCode, &str)>,
) {
    let plugin_id = identity.plugin_id();
    let level = match error {
        Some((code, _)) => log_level_for_error(code),
        None => "info",
    };
    let mut message = format!("target={target} auth={authorization}");
    if let Some((_, text)) = error {
        message.push_str(&format!(" error={text}"));
    }
    state.logger().log_system(
        level,
        identity.workspace_id(),
        plugin_id.as_ref(),
        audit_event_for_method(method),
        result,
        Some(message.as_str()),
    );
}

// 按错误码决定日志级别：调用方/业务拒绝记 warn，系统与环境故障记 error。
pub(super) fn log_level_for_error(code: ErrorCode) -> &'static str {
    code.log_level()
}

// 从入参提取审计目标：路径类 API 只保留文件名，fetch 只记主机名，避免日志泄露细节。
pub(super) fn audit_target_for(method: &str, params: &Value) -> String {
    if method == "fetch" {
        let Some(raw) = params.get("url").and_then(Value::as_str) else {
            return "-".to_string();
        };
        return match reqwest::Url::parse(raw) {
            Ok(url) => url
                .host_str()
                .map(|host| host.to_ascii_lowercase())
                .unwrap_or_else(|| "-".to_string()),
            Err(_) => "-".to_string(),
        };
    }
    let is_path_api = method.starts_with("storage.") || method.starts_with("workspace.");
    if !is_path_api {
        return "-".to_string();
    }
    let Some(raw) = params.get("path").and_then(Value::as_str) else {
        return "-".to_string();
    };
    mask_audit_path(raw)
}

// 路径脱敏：只取最后一段文件名，空路径记 `(root)`，越界段记 `-`。
pub(super) fn mask_audit_path(raw: &str) -> String {
    if raw.is_empty() {
        return "(root)".to_string();
    }
    let normalized = raw.replace('\\', "/");
    let mut last: Option<&str> = None;
    for segment in normalized.split('/') {
        if segment.is_empty() {
            continue;
        }
        last = Some(segment);
    }
    match last {
        Some(value) if value == "." || value == ".." => "-".to_string(),
        Some(value) => value.to_string(),
        None => "(root)".to_string(),
    }
}

// 授权判断文本：注册表标记需要 workspace 或 network 授权的方法，被拒记 denied，其余记 not_required。
pub(super) fn authorization_label(method: &str, error_code: Option<ErrorCode>) -> &'static str {
    let Some(spec) = plugin_method(method) else {
        return "not_required";
    };
    let needs_permission = matches!(
        spec.permission,
        PermissionKind::Workspace | PermissionKind::Fetch
    );
    if !needs_permission {
        return "not_required";
    }
    if error_code == Some(ErrorCode::PermissionDenied) {
        return "denied";
    }
    "allowed"
}
