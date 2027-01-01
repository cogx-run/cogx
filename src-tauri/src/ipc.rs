//! Tauri IPC 入口：Weblet 的请求与推送统一走二进制帧，复用与 WS 相同的分发、鉴权与审计。
//!
//! Weblet 令牌不出现在页面 JS 中：命令侧直接按 WebView 标签查内存令牌表识别身份。

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;

use cogx_core::contract::PageConnectionId;
use serde_json::Value;
use tauri::AppHandle;
use tauri::Manager;
use tauri::Webview;
use tauri::ipc::Channel;
use tauri::ipc::InvokeBody;
use tauri::ipc::InvokeResponseBody;
use tauri::ipc::Request;
use tauri::ipc::Response;

use crate::server::dispatch;
use crate::state::ServerState;
use crate::window::WindowContext;
use cogx_core::lock_recover;

/// Weblet IPC 运行时状态：webview 标签到页面连接的映射。
#[derive(Default)]
pub struct IpcRuntime {
    connections: Mutex<HashMap<String, PageConnectionId>>,
}

impl IpcRuntime {
    // 记录指定 webview 的页面连接，返回被替换的旧连接编号。
    fn replace(&self, label: String, connection_id: PageConnectionId) -> Option<PageConnectionId> {
        let mut connections = lock_recover(&self.connections);
        connections.insert(label, connection_id)
    }

    // 读取指定 webview 当前的页面连接编号。
    fn connection_id(&self, label: &str) -> Option<PageConnectionId> {
        let connections = lock_recover(&self.connections);
        connections.get(label).copied()
    }

    // 移除指定 webview 的页面连接记录。
    fn remove(&self, label: &str) -> Option<PageConnectionId> {
        let mut connections = lock_recover(&self.connections);
        connections.remove(label)
    }

    // 仅当映射仍指向指定连接时移除，避免旧连接的收尾误删新连接。
    fn remove_if_matches(&self, label: &str, connection_id: PageConnectionId) -> bool {
        let mut connections = lock_recover(&self.connections);
        if connections.get(label) != Some(&connection_id) {
            return false;
        }
        connections.remove(label);
        true
    }
}

/// `cogx_ipc_open`：Weblet 注入脚本登记推送通道，创建页面连接并转发后续二进制推送帧。
#[tauri::command]
pub async fn cogx_ipc_open(
    app: AppHandle,
    webview: Webview,
    channel: Channel<InvokeResponseBody>,
) -> Result<(), String> {
    let label = webview.label().to_string();
    let context = app.state::<WindowContext>();
    if let Err(error) = weblet_plugin_identity(&context.server, &webview).await {
        log_ipc_error(&context.server, "OPEN_REJECTED", error.as_str());
        return Err(error);
    }
    let (connection_id, _tx, mut rx) = context
        .server
        .core
        .call(|core| core.register_connection())
        .await
        .map_err(|error| error.to_string())?;
    let previous = app
        .state::<IpcRuntime>()
        .replace(label.clone(), connection_id);
    if let Some(previous) = previous {
        let _ = context
            .server
            .core
            .call(move |core| core.cleanup_connection(previous))
            .await;
    }
    let cleanup_app = app.clone();
    let cleanup_label = label.clone();
    context.server.logger().log_system(
        "info",
        None,
        None,
        "weblet.ipc",
        "OPENED",
        Some(label.as_str()),
    );
    tauri::async_runtime::spawn(async move {
        while let Some(bytes) = rx.recv().await {
            if channel.send(InvokeResponseBody::Raw(bytes)).is_err() {
                break;
            }
        }
        // 通道断开：只清理仍指向本连接的映射与页面连接，不影响重新打开的新连接。
        if let Some(runtime) = cleanup_app.try_state::<IpcRuntime>()
            && runtime.remove_if_matches(&cleanup_label, connection_id)
            && let Some(context) = cleanup_app.try_state::<WindowContext>()
        {
            let _ = context
                .server
                .core
                .call(move |core| core.cleanup_connection(connection_id))
                .await;
            context.server.logger().log_system(
                "info",
                None,
                None,
                "weblet.ipc",
                "CLOSED",
                Some(cleanup_label.as_str()),
            );
        }
    });
    Ok(())
}

// 取当前 WebView 的 Weblet 插件令牌与身份；非 Weblet、标签不匹配或页面偏离声明源一律拒绝。
async fn weblet_plugin_identity(
    server: &ServerState,
    webview: &Webview,
) -> Result<
    (
        cogx_core::identity::Token,
        cogx_core::identity::TokenIdentity,
    ),
    String,
> {
    let window_label = webview.label().to_string();
    let lookup_label = window_label.clone();
    let found = server
        .core
        .call(move |core| {
            let identity = core.plugin_window_identity(&lookup_label);
            let declared_url = core.plugin_weblet_url(&lookup_label);
            identity.map(|(token, identity)| (token, identity, declared_url))
        })
        .await
        .map_err(|error| error.to_string())?;
    let (token, identity, declared_url) =
        found.ok_or_else(|| "weblet window has no plugin instance".to_string())?;
    if !weblet_ipc_allowed(Some(&identity), &window_label) {
        return Err("window is not a weblet plugin".to_string());
    }
    let declared_url = declared_url.ok_or_else(|| "weblet declaration missing".to_string())?;
    if !weblet_origin_matches(webview, &declared_url) {
        return Err("weblet page origin is not allowed".to_string());
    }
    Ok((token, identity))
}

// 当前页面是否仍处于 Weblet 声明站点的同源页面内。
fn weblet_origin_matches(webview: &Webview, declared_url: &str) -> bool {
    let Ok(current) = webview.url() else {
        return false;
    };
    let Ok(declared) = tauri::Url::parse(declared_url) else {
        return false;
    };
    same_origin(&current, &declared)
}

// 比较两个 URL 的源（协议 + 主机 + 端口）：Weblet 只在声明站点的同源页面开放插件 API。
fn same_origin(current: &tauri::Url, declared: &tauri::Url) -> bool {
    let http_like = |url: &tauri::Url| url.scheme() == "http" || url.scheme() == "https";
    if !http_like(current) || !http_like(declared) {
        return false;
    }
    current.scheme() == declared.scheme()
        && current.host_str() == declared.host_str()
        && current.port_or_known_default() == declared.port_or_known_default()
}

// 校验 Weblet IPC 身份：必须是插件实例、窗口标签匹配且承载在 Weblet 窗口内。
fn weblet_ipc_allowed(
    identity: Option<&cogx_core::identity::TokenIdentity>,
    window_label: &str,
) -> bool {
    let Some(identity) = identity else {
        return false;
    };
    identity.is_plugin()
        && identity.window_label() == Some(window_label)
        && cogx_core::address::is_weblet_label(window_label)
}

/// `cogx_ipc`：接收一帧二进制请求，复用统一分发后返回编码好的二进制响应帧。
///
/// 正常走自定义协议时请求体是 Raw 字节；远程页面 CSP 拦截自定义协议会回退到 postMessage，
/// 此时 ArrayBuffer 被序列化成 JSON 数字数组，这里一并兼容。
#[tauri::command]
pub async fn cogx_ipc(
    app: AppHandle,
    webview: Webview,
    request: Request<'_>,
) -> Result<Response, String> {
    let label = webview.label().to_string();
    let context = app.state::<WindowContext>();
    let body = match request.body() {
        InvokeBody::Raw(bytes) => bytes.clone(),
        InvokeBody::Json(value) => match json_bytes_to_vec(value) {
            Some(bytes) => bytes,
            None => {
                log_ipc_error(
                    &context.server,
                    "INVALID_PAYLOAD",
                    "ipc payload must be binary",
                );
                return Err("ipc payload must be binary".to_string());
            }
        },
    };
    let connection_id = match app.state::<IpcRuntime>().connection_id(&label) {
        Some(value) => value,
        None => {
            log_ipc_error(&context.server, "NOT_OPEN", "ipc channel is not open");
            return Err("ipc channel is not open".to_string());
        }
    };
    let (token, server) = match weblet_plugin_identity(&context.server, &webview).await {
        Ok((token, _identity)) => (token, Arc::clone(&context.server)),
        Err(error) => {
            log_ipc_error(&context.server, "REJECTED", error.as_str());
            return Err(error);
        }
    };
    let Some(response) =
        dispatch::process_binary_request(&server, connection_id, body, "ipc", Some(token)).await
    else {
        log_ipc_error(&server, "INVALID_FRAME", "invalid ipc frame");
        return Err("invalid ipc frame".to_string());
    };
    Ok(Response::new(response))
}

// 兼容 Tauri postMessage 回退路径：ArrayBuffer 会被序列化成 JSON 数字数组。
fn json_bytes_to_vec(value: &Value) -> Option<Vec<u8>> {
    let items = value.as_array()?;
    let mut bytes = Vec::with_capacity(items.len());
    for item in items {
        let number = item.as_u64()?;
        bytes.push(u8::try_from(number).ok()?);
    }
    Some(bytes)
}

// 记录 Weblet IPC 失败原因，便于排查远程页面注入与调用问题。
fn log_ipc_error(server: &ServerState, result: &str, detail: &str) {
    server
        .logger()
        .log_system("warn", None, None, "weblet.ipc", result, Some(detail));
}

/// 窗口销毁时清理 Weblet 的 IPC 连接映射与页面连接。
pub(crate) fn cleanup_weblet(app: &AppHandle, label: &str) {
    let Some(runtime) = app.try_state::<IpcRuntime>() else {
        return;
    };
    let Some(connection_id) = runtime.remove(label) else {
        return;
    };
    crate::window::spawn_core_task(app, "weblet.ipc.cleanup", move |core| {
        core.cleanup_connection(connection_id);
    });
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::IpcRuntime;
    use super::json_bytes_to_vec;
    use super::weblet_ipc_allowed;
    use cogx_core::contract::PageConnectionId;
    use cogx_core::contract::PluginMode;
    use cogx_core::contract::PluginName;
    use cogx_core::contract::SourceId;
    use cogx_core::contract::WorkspaceId;
    use cogx_core::identity::TokenIdentity;

    // 覆盖：同一 webview 重复登记替换旧连接，移除后查询为空。
    #[test]
    fn tracks_and_replaces_webview_connections() {
        let runtime = IpcRuntime::default();
        assert_eq!(runtime.connection_id("weblet-w-00-local-demo"), None);
        assert_eq!(
            runtime.replace("weblet-w-00-local-demo".to_string(), PageConnectionId(1)),
            None
        );
        assert_eq!(
            runtime.replace("weblet-w-00-local-demo".to_string(), PageConnectionId(2)),
            Some(PageConnectionId(1))
        );
        assert_eq!(
            runtime.connection_id("weblet-w-00-local-demo"),
            Some(PageConnectionId(2))
        );
        assert_eq!(
            runtime.remove("weblet-w-00-local-demo"),
            Some(PageConnectionId(2))
        );
        assert_eq!(runtime.connection_id("weblet-w-00-local-demo"), None);
        assert_eq!(runtime.remove("weblet-w-00-local-demo"), None);
    }

    // 覆盖：Weblet IPC 只接受匹配 Weblet 窗口标签的插件令牌。
    #[test]
    fn weblet_ipc_requires_matching_plugin_window() -> anyhow::Result<()> {
        let identity = TokenIdentity::plugin(
            WorkspaceId::parse("w-00")?,
            SourceId::local(),
            PluginName::parse("site")?,
            PluginMode::Solo,
            "weblet-w-00-local-site".to_string(),
            1765584000123,
            cogx_core::contract::AuthRecord::default(),
        );
        assert!(weblet_ipc_allowed(
            Some(&identity),
            "weblet-w-00-local-site"
        ));
        assert!(!weblet_ipc_allowed(Some(&identity), "solo-w-00-local-site"));
        assert!(!weblet_ipc_allowed(None, "weblet-w-00-site"));
        Ok(())
    }

    // 覆盖：postMessage 回退的数字数组只接受 0-255 的整数，其余形态返回 None。
    #[test]
    fn converts_json_byte_array() {
        let bytes = serde_json::json!([0, 1, 127, 255]);
        assert_eq!(json_bytes_to_vec(&bytes), Some(vec![0, 1, 127, 255]));
        assert_eq!(json_bytes_to_vec(&serde_json::json!([])), Some(Vec::new()));
        assert_eq!(json_bytes_to_vec(&serde_json::json!([256])), None);
        assert_eq!(json_bytes_to_vec(&serde_json::json!([-1])), None);
        assert_eq!(json_bytes_to_vec(&serde_json::json!([1.5])), None);
        assert_eq!(json_bytes_to_vec(&serde_json::json!({"0": 1})), None);
    }

    // 覆盖：仅当映射仍指向指定连接时才移除，旧连接收尾不误删新连接。
    #[test]
    fn remove_if_matches_keeps_newer_connection() {
        let runtime = IpcRuntime::default();
        runtime.replace("weblet-a".to_string(), PageConnectionId(1));
        assert!(!runtime.remove_if_matches("weblet-a", PageConnectionId(2)));
        assert_eq!(runtime.connection_id("weblet-a"), Some(PageConnectionId(1)));
        assert!(runtime.remove_if_matches("weblet-a", PageConnectionId(1)));
        assert_eq!(runtime.connection_id("weblet-a"), None);
    }

    // 覆盖：Weblet 同源校验只接受协议、主机、端口一致的 http/https 页面。
    #[test]
    fn same_origin_requires_scheme_host_port_match() -> anyhow::Result<()> {
        let declared = tauri::Url::parse("https://example.com/app/index.html")?;
        assert!(super::same_origin(
            &tauri::Url::parse("https://example.com/login")?,
            &declared
        ));
        assert!(super::same_origin(
            &tauri::Url::parse("https://example.com:443/other")?,
            &declared
        ));
        assert!(!super::same_origin(
            &tauri::Url::parse("http://example.com/app")?,
            &declared
        ));
        assert!(!super::same_origin(
            &tauri::Url::parse("https://evil.example.com/app")?,
            &declared
        ));
        assert!(!super::same_origin(
            &tauri::Url::parse("https://example.com:8443/app")?,
            &declared
        ));
        assert!(!super::same_origin(
            &tauri::Url::parse("about:blank")?,
            &declared
        ));
        Ok(())
    }
}
