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
use serde_json::Value;
use serde_json::json;

use self::audit::audit_target_for;
use self::audit::authorization_label;
use self::audit::log_api_audit;
use self::audit::log_level_for_error;
use self::auth::handle_request_auth;
use self::events::handle_events_emit;
use self::events::handle_events_off;
use self::events::handle_events_on;
use self::fetch::handle_fetch;
use self::internal::handle_open_devtools;
use self::internal::handle_page_ready;
use self::internal::handle_page_state;
use self::internal::handle_ready;
use self::internal::handle_start_dragging;
use self::notify::handle_confirm;
use self::notify::handle_notify;
use self::open_url::handle_open_url;
use self::plugin::handle_plugin_exit;
use self::plugin::handle_plugin_run;
use self::storage::handle_storage_delete;
use self::storage::handle_storage_list;
use self::storage::handle_storage_read;
use self::storage::handle_storage_usage;
use self::storage::handle_storage_write;
use self::timer::handle_timer_after;
use self::timer::handle_timer_at;
use self::timer::handle_timer_clear;
use self::timer::handle_timer_every;
use self::workspace::handle_workspace_delete;
use self::workspace::handle_workspace_list;
use self::workspace::handle_workspace_read;
use self::workspace::handle_workspace_write;
use crate::host;
use crate::state::ServerState;

mod audit;
mod auth;
mod events;
mod fetch;
mod file_params;
mod inbound;
mod internal;
mod notify;
mod open_url;
mod plugin;
mod storage;
mod timer;
mod weblet;
mod workspace;

pub(crate) use self::inbound::process_binary_message;
pub(crate) use self::inbound::process_binary_request;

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
struct PluginCall<'a> {
    state: &'a Arc<ServerState>,
    connection_id: PageConnectionId,
    workspace_id: WorkspaceId,
    plugin_id: PluginId,
    domain: String,
    auth: &'a AuthRecord,
    method: &'a str,
    params: Value,
    payload: &'a [u8],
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
    // 第一道与第二道门：Host 已由中间件校验，这里查令牌表识别身份。
    let token_text = frame.token.clone();
    let identity = state
        .core
        .call_blocking(move |core| core.authenticate(&token_text))
        .unwrap_or(None);
    let identity = match identity {
        Some(value) => value,
        None => {
            let token_text = frame.token.clone();
            let ended = state
                .core
                .call_blocking(move |core| core.is_token_ended(&token_text))
                .unwrap_or(false);
            if ended {
                return RequestResponse::empty(ResponseFrame::error(
                    frame.id,
                    HostError::new(ErrorCode::NotFound, "plugin instance has ended"),
                ));
            }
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
    };
    if identity.is_host_window() {
        // 宿主窗口令牌按作用域进入宿主方法表；宿主请求不接受原始二进制载荷。
        let host_identity = identity.clone();
        if let Err(error) = state
            .core
            .call_blocking(move |core| core.register_host_connection(connection_id, &host_identity))
        {
            state.logger().log_system(
                "error",
                None,
                None,
                "dispatch.host",
                "INTERNAL",
                Some(error.to_string().as_str()),
            );
        }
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
    let Some(domain) = identity.domain() else {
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
    // 令牌有效才把连接挂到实例上；连接本身不做身份绑定。
    let connection_domain = domain.clone();
    if let Err(error) = state.core.call_blocking(move |core| {
        let mut tokens = core
            .tokens()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        tokens.add_connection(&connection_domain, connection_id);
    }) {
        state.logger().log_system(
            "error",
            None,
            None,
            "dispatch.plugin",
            "INTERNAL",
            Some(error.to_string().as_str()),
        );
    }
    let RequestFrame {
        id,
        token: _,
        method,
        params,
    } = frame;
    let audit_target = audit_target_for(method.as_str(), &params);
    let is_internal = method.starts_with("internal.");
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
        return Err(CogxError::invalid_argument(
            "binary payload is only supported by storage.write, workspace.write, fetch and events.emit",
        )
        .into());
    }
    // 限流统一在分发入口按注册表判定：命中高风险方法才检查，正常业务方法不限流。
    if let Some(limit) = spec.rate_limit {
        let check_workspace = workspace_id.clone();
        let check_plugin = plugin_id.clone();
        let decision = state.core.call_blocking(move |core| {
            let decision =
                core.check_rate_limit(&check_workspace, &check_plugin, limit.key, limit.rule);
            if let RateDecision::RateLimited { first_in_window } = decision {
                core.log_rate_limited(
                    &check_workspace,
                    &check_plugin,
                    limit.key,
                    limit.detail,
                    first_in_window,
                );
                if limit.alert {
                    core.emit_rate_limit_alert(&check_workspace, &check_plugin, limit.key);
                }
            }
            decision
        })?;
        match decision {
            RateDecision::RateLimited { .. } => {
                return Err(CogxError::new(
                    ErrorCode::RateLimited,
                    format!("{} rate limit exceeded", limit.key),
                )
                .into());
            }
            RateDecision::Merge => return Ok(DispatchOutput::json(json!({ "ok": true }))),
            RateDecision::Allow => {}
        }
    }
    dispatch_plugin_method(PluginCall {
        state,
        connection_id,
        workspace_id,
        plugin_id,
        domain,
        auth,
        method,
        params,
        payload,
    })
    .await
}

// 插件方法分发表：每个方法在这里登记一次名称与处理器，分发与注册表比对都基于同一份名单。
macro_rules! plugin_methods {
    (($state:ident, $connection:ident, $workspace:ident, $plugin:ident, $domain:ident, $auth:ident, $method:ident, $params:ident, $payload:ident) => { $( $name:literal => $handler:expr ),* $(,)? }) => {
        /// 分发层实际登记的方法名，供一致性测试与注册表比对。
        #[cfg(test)]
        pub(super) const DISPATCHED_PLUGIN_METHODS: &[&str] = &[ $( $name ),* ];

        async fn dispatch_plugin_method(call: PluginCall<'_>) -> anyhow::Result<DispatchOutput> {
            let PluginCall {
                state: $state,
                connection_id: $connection,
                workspace_id: $workspace,
                plugin_id: $plugin,
                domain: $domain,
                auth: $auth,
                method: $method,
                params: $params,
                payload: $payload,
            } = call;
            match $method {
                $( $name => $handler, )*
                other => Err(CogxError::new(
                    ErrorCode::NotSupported,
                    format!("method not supported: {other}"),
                )
                .into()),
            }
        }
    };
}

plugin_methods! {
    (state, connection_id, workspace_id, plugin_id, domain, auth, method, params, payload) => {
    "internal.ready" => Ok(DispatchOutput::json(handle_ready(
        state,
        connection_id,
        &domain,
        &workspace_id,
        &plugin_id,
        params,
    )?)),
    "internal.page_ready" => Ok(DispatchOutput::json(handle_page_ready(
        state,
        &domain,
        &workspace_id,
        &plugin_id,
        params,
    )?)),
    "internal.page_state" => Ok(DispatchOutput::json(handle_page_state(
        state,
        connection_id,
        params,
    )?)),
    "internal.start_dragging" => {
        Ok(DispatchOutput::json(handle_start_dragging(state, &domain)?))
    },
    "internal.open_devtools" => Ok(DispatchOutput::json(handle_open_devtools(state, &domain)?)),
    "internal.weblet_local_fetch" => {
        weblet::handle_weblet_local_fetch(state, &domain, params).await
    },
    "events.on" => Ok(DispatchOutput::json(handle_events_on(
        state,
        connection_id,
        &workspace_id,
        &plugin_id,
        params,
    )?)),
    "events.off" => Ok(DispatchOutput::json(handle_events_off(
        state,
        connection_id,
        params,
    )?)),
    "events.emit" => Ok(DispatchOutput::json(handle_events_emit(
        state,
        &workspace_id,
        &plugin_id,
        params,
        payload,
    )?)),
    "storage.read" => handle_storage_read(state, &workspace_id, &plugin_id, params),
    "storage.write" => handle_storage_write(state, &workspace_id, &plugin_id, params, payload),
    "storage.list" => handle_storage_list(state, &workspace_id, &plugin_id, params),
    "storage.delete" => handle_storage_delete(state, &workspace_id, &plugin_id, params),
    "storage.usage" => handle_storage_usage(state, &workspace_id, &plugin_id, auth),
    "workspace.read" => handle_workspace_read(state, &workspace_id, auth, params),
    "workspace.write" => handle_workspace_write(state, &workspace_id, auth, params, payload),
    "workspace.list" => handle_workspace_list(state, &workspace_id, auth, params),
    "workspace.delete" => handle_workspace_delete(state, &workspace_id, auth, params),
    "timer.every" => Ok(DispatchOutput::json(handle_timer_every(
        state,
        connection_id,
        &workspace_id,
        &plugin_id,
        &domain,
        params,
    )?)),
    "timer.after" => Ok(DispatchOutput::json(handle_timer_after(
        state,
        connection_id,
        &workspace_id,
        &plugin_id,
        &domain,
        params,
    )?)),
    "timer.at" => Ok(DispatchOutput::json(handle_timer_at(
        state,
        connection_id,
        &workspace_id,
        &plugin_id,
        &domain,
        params,
    )?)),
    "timer.clear" => Ok(DispatchOutput::json(handle_timer_clear(
        state,
        connection_id,
        params,
    )?)),
    "notify" => Ok(DispatchOutput::json(handle_notify(
        state,
        &workspace_id,
        &plugin_id,
        params,
    )?)),
    "confirm" => handle_confirm(state, &workspace_id, &plugin_id, params)
        .await
        .map(DispatchOutput::json),
    "openUrl" => Ok(DispatchOutput::json(handle_open_url(
        state,
        &workspace_id,
        &plugin_id,
        params,
    )?)),
    "requestAuth" => Ok(DispatchOutput::json(handle_request_auth(
        state,
        &workspace_id,
        &plugin_id,
        params,
    )?)),
    "plugin.run" => Ok(DispatchOutput::json(handle_plugin_run(
        state,
        &workspace_id,
        &plugin_id,
        params,
    )?)),
    "plugin.exit" => Ok(DispatchOutput::json(handle_plugin_exit(
        state,
        &workspace_id,
        &plugin_id,
        &domain,
    )?)),
    "fetch" => handle_fetch(state, &workspace_id, &plugin_id, auth, params, payload).await,
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
