// 插件 API 分发层：帧解析、身份识别、方法分流与统一响应编码。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::RateDecision;
use cogx_core::contract::AuthRecord;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::HostError;
use cogx_core::contract::PageConnectionId;
use cogx_core::contract::PluginId;
use cogx_core::contract::RequestFrame;
use cogx_core::contract::ResponseFrame;
use cogx_core::contract::WorkspaceId;
use cogx_core::contract::plugin_method;
use cogx_core::host_error_from;
use cogx_core::identity::TokenIdentity;
use cogx_core::runtime::state::RequestAdmission;
use serde_json::Value;
use serde_json::json;

use self::audit::audit_target_for;
use self::audit::authorization_label;
use self::audit::log_api_audit;
use self::audit::log_level_for_error;
use crate::host;
use crate::state::ServerState;

mod audit;
mod auth;
mod events;
mod fetch;
mod file_params;
mod files;
mod inbound;
mod internal;
mod notify;
mod open_url;
mod plugin;
mod storage;
mod table;
mod timer;
mod weblet;
mod window;

pub(crate) use self::inbound::process_binary_message;
pub(crate) use self::inbound::process_binary_request;
use self::table::dispatch_plugin_method;

/// 分发处理器的统一返回值：JSON 结果加可选的原始二进制载荷。
struct DispatchOutput {
    /// 写入响应帧头 `result` 字段的 JSON。
    result: Value,
    /// 写入响应帧载荷的原始字节；纯文本方法为空。
    payload: Option<Vec<u8>>,
}

impl DispatchOutput {
    /// 构造不带原始载荷的 JSON 输出。
    fn json(result: Value) -> Self {
        Self {
            result,
            payload: None,
        }
    }
}

/// 插件请求上下文：分发前提取好的身份、参数与载荷，交给方法分发表。
/// 全部字段装箱为自有值，避免在业务结构体上出现显式生命周期；载荷仍按借用传递，不做额外拷贝。
struct PluginCall {
    state: Arc<ServerState>,
    connection_id: PageConnectionId,
    workspace_id: WorkspaceId,
    plugin_id: PluginId,
    domain: String,
    auth: AuthRecord,
    method: String,
    params: Value,
}

/// 与传输无关的请求处理结果：响应帧加可选原始载荷，由传输层自行编码发送。
pub(crate) struct RequestResponse {
    /// 响应帧头。
    pub(crate) frame: ResponseFrame,
    /// 响应原始载荷；纯文本响应为空。
    pub(crate) payload: Vec<u8>,
}

impl RequestResponse {
    /// 构造无载荷响应。
    fn empty(frame: ResponseFrame) -> Self {
        Self {
            frame,
            payload: Vec::new(),
        }
    }
}

/// 与传输无关的请求处理入口：校验令牌、挂接连接并分派宿主/插件方法表。
///
/// WS 与 Tauri IPC 都只需解析出自己的 `RequestFrame` 与原始载荷后调用这里，
/// 再把返回的响应帧按各自传输方式发回；业务层不感知下层传输。
pub(crate) async fn handle_request(
    state: &Arc<ServerState>,
    connection_id: PageConnectionId,
    frame: RequestFrame,
    payload: &[u8],
    transport: &str,
) -> RequestResponse {
    // 第一道与第二道门：Host 已由中间件校验；一次 Core 往返完成令牌认证、连接挂接与限流判定。
    let token_text = frame.token.clone();
    let method_text = frame.method.clone();
    let admission = match state
        .core
        .call(move |core| core.admit_request(&token_text, connection_id, &method_text))
        .await
    {
        Ok(value) => value,
        Err(error) => {
            let message = error.to_string();
            state.logger().log_system(
                "error",
                None,
                None,
                "request.admit",
                "INTERNAL",
                Some(message.as_str()),
            );
            return RequestResponse::empty(ResponseFrame::error(
                frame.id,
                HostError::new(ErrorCode::Internal, "request admission failed"),
            ));
        }
    };
    let (identity, rate_decision) = match admission {
        RequestAdmission::Ended => {
            return RequestResponse::empty(ResponseFrame::error(
                frame.id,
                HostError::new(ErrorCode::NotFound, "plugin instance has ended"),
            ));
        }
        RequestAdmission::Denied => {
            let auth_event = format!("{transport}.auth");
            state.logger().log_system(
                "warn",
                None,
                None,
                auth_event.as_str(),
                "PERMISSION_DENIED",
                Some("missing or invalid token"),
            );
            return RequestResponse::empty(ResponseFrame::error(
                frame.id,
                HostError::new(ErrorCode::PermissionDenied, "missing or invalid token"),
            ));
        }
        RequestAdmission::Authenticated {
            identity,
            rate_decision,
        } => (identity, rate_decision),
    };
    if identity.is_host_window() {
        // 宿主窗口令牌按作用域进入宿主方法表；宿主请求不接受原始二进制载荷。
        if !payload.is_empty() {
            state.logger().log_system(
                "warn",
                None,
                None,
                frame.method.as_str(),
                "INVALID_ARGUMENT",
                Some("host method does not accept binary payload"),
            );
            return RequestResponse::empty(ResponseFrame::error(
                frame.id,
                HostError::new(
                    ErrorCode::InvalidArgument,
                    "host method does not accept binary payload",
                ),
            ));
        }
        return match host::dispatch_host(state, &identity, frame.method.as_str(), frame.params)
            .await
        {
            Ok(result) => RequestResponse::empty(ResponseFrame::ok(frame.id, result)),
            Err(error) => {
                let host_error = host_error_from(error);
                state.logger().log_system(
                    log_level_for_error(host_error.code),
                    None,
                    None,
                    frame.method.as_str(),
                    host_error.code.as_str(),
                    Some(host_error.message.as_str()),
                );
                RequestResponse::empty(ResponseFrame::error(frame.id, host_error))
            }
        };
    }
    let Some(_domain) = identity.domain() else {
        state.logger().log_system(
            "error",
            None,
            None,
            frame.method.as_str(),
            "INTERNAL",
            Some("token identity is incomplete"),
        );
        return RequestResponse::empty(ResponseFrame::error(
            frame.id,
            HostError::new(ErrorCode::Internal, "token identity is incomplete"),
        ));
    };
    let RequestFrame {
        id,
        token: _,
        method,
        params,
    } = frame;
    let audit_target = audit_target_for(method.as_str(), &params);
    let is_internal = method.starts_with("internal.");
    // 壁纸镜像写保护：正常插件与壁纸镜像同时运行时，仅正常插件可以写入与产生副作用；
    // 壁纸镜像的写请求全部伪造成功且不落盘、不发请求，读取、订阅、定时器与 fetch 不受影响。
    if identity.is_wallpaper()
        && let Some(fake) = wallpaper_blocked_output(method.as_str())
        && let (Some(workspace_id), Some(plugin_id)) =
            (identity.workspace_id().cloned(), identity.plugin_id())
    {
        let normal_running = state
            .core
            .call(move |core| core.has_plugin_instance(&workspace_id, &plugin_id))
            .await
            .unwrap_or(false);
        if normal_running {
            if !is_internal {
                let authorization = authorization_label(method.as_str(), None);
                log_api_audit(
                    state,
                    &identity,
                    method.as_str(),
                    "OK",
                    authorization,
                    &audit_target,
                    None,
                );
            }
            return RequestResponse {
                frame: ResponseFrame::ok(id, fake.result),
                payload: fake.payload.unwrap_or_default(),
            };
        }
    }
    // 限流判定已在准入阶段完成：拒绝不重复写审计，合并调用按成功返回。
    if let Some(RateDecision::RateLimited { .. }) = rate_decision {
        let limit_key = plugin_method(method.as_str())
            .and_then(|spec| spec.rate_limit)
            .map(|limit| limit.key)
            .unwrap_or(method.as_str());
        return RequestResponse::empty(ResponseFrame::error(
            id,
            HostError::new(
                ErrorCode::RateLimited,
                format!("{limit_key} rate limit exceeded"),
            ),
        ));
    }
    if let Some(RateDecision::Merge) = rate_decision {
        if !is_internal {
            let authorization = authorization_label(method.as_str(), None);
            log_api_audit(
                state,
                &identity,
                method.as_str(),
                "OK",
                authorization,
                &audit_target,
                None,
            );
        }
        return RequestResponse::empty(ResponseFrame::ok(id, json!({ "ok": true })));
    }
    let result = dispatch_plugin(
        state,
        connection_id,
        &identity,
        method.as_str(),
        params,
        payload,
    )
    .await;
    match result {
        Ok(output) => {
            // 审计只记录 window.cogx 公开 API 调用；内部握手与心跳不写审计日志。
            if !is_internal {
                let authorization = authorization_label(method.as_str(), None);
                log_api_audit(
                    state,
                    &identity,
                    method.as_str(),
                    "OK",
                    authorization,
                    &audit_target,
                    None,
                );
            }
            RequestResponse {
                frame: ResponseFrame::ok(id, output.result),
                payload: output.payload.unwrap_or_default(),
            }
        }
        Err(error) => {
            let plugin_error = host_error_from(error);
            // 限流拒绝已由分发方法按窗口聚合记录，这里不再逐条写审计日志。
            if plugin_error.code != ErrorCode::RateLimited && !is_internal {
                let authorization = authorization_label(method.as_str(), Some(plugin_error.code));
                log_api_audit(
                    state,
                    &identity,
                    method.as_str(),
                    plugin_error.code.as_str(),
                    authorization,
                    &audit_target,
                    Some((plugin_error.code, plugin_error.message.as_str())),
                );
            }
            RequestResponse::empty(ResponseFrame::error(id, plugin_error))
        }
    }
}

// 插件方法表：按 method 名分派内部握手、心跳、事件与 storage 处理。
async fn dispatch_plugin(
    state: &Arc<ServerState>,
    connection_id: PageConnectionId,
    identity: &TokenIdentity,
    method: &str,
    params: Value,
    payload: &[u8],
) -> anyhow::Result<DispatchOutput> {
    let workspace_id = match identity.workspace_id() {
        Some(value) => value.clone(),
        None => {
            return Err(CogxError::invalid_argument("plugin token missing workspace id").into());
        }
    };
    let auth = match identity.auth() {
        Some(value) => value,
        None => {
            return Err(CogxError::internal("plugin token missing auth snapshot").into());
        }
    };
    let plugin_id = match identity.plugin_id() {
        Some(value) => value,
        None => {
            return Err(CogxError::invalid_argument("plugin token missing plugin id").into());
        }
    };
    let domain = match identity.domain() {
        Some(value) => value,
        None => {
            return Err(CogxError::invalid_argument("plugin token missing domain").into());
        }
    };
    let spec = match plugin_method(method) {
        Some(value) => value,
        None => {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                format!("method not supported: {method}"),
            )
            .into());
        }
    };
    if !payload.is_empty() && !spec.binary_payload {
        return Err(CogxError::invalid_argument("method does not accept a binary payload").into());
    }
    dispatch_plugin_method(
        PluginCall {
            state: Arc::clone(state),
            connection_id,
            workspace_id,
            plugin_id,
            domain,
            auth: auth.clone(),
            method: method.to_string(),
            params,
        },
        payload,
    )
    .await
}

// 壁纸镜像在正常插件共存时会被拦截的方法：返回伪造成功响应；读取、订阅、定时器与 fetch 不在其中。
fn wallpaper_blocked_output(method: &str) -> Option<DispatchOutput> {
    match method {
        "confirm" => Some(DispatchOutput::json(json!({ "confirmed": false }))),
        "storage.write"
        | "storage.delete"
        | "workspace.write"
        | "workspace.delete"
        | "events.emit"
        | "notify"
        | "openUrl"
        | "requestAuth"
        | "plugin.run"
        | "plugin.exit"
        | "window.minimize"
        | "window.toggle_maximize"
        | "window.toggle_fullscreen"
        | "window.close"
        | "internal.open_plugin_settings"
        | "internal.open_devtools"
        | "internal.start_dragging" => Some(DispatchOutput::json(json!({ "ok": true }))),
        _ => None,
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
