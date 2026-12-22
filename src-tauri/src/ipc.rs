//! Tauri IPC 入口：Weblet 的请求与推送统一走二进制帧，复用与 WS 相同的分发、鉴权与审计。
//!
//! Weblet 令牌不出现在页面 JS 中：命令侧直接按 WebView 标签查内存令牌表识别身份。

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;

use cogx_core::contract::PageConnectionId;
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

/// Weblet IPC 运行时状态：webview 标签到页面连接的映射。
#[derive(Default)]
pub struct IpcRuntime {
    connections: Mutex<HashMap<String, PageConnectionId>>,
}

impl IpcRuntime {
    // 记录指定 webview 的页面连接，返回被替换的旧连接编号。
    fn replace(&self, label: String, connection_id: PageConnectionId) -> Option<PageConnectionId> {
        let mut connections = self
            .connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        connections.insert(label, connection_id)
    }

    // 读取指定 webview 当前的页面连接编号。
    fn connection_id(&self, label: &str) -> Option<PageConnectionId> {
        let connections = self
            .connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        connections.get(label).copied()
    }

    // 移除指定 webview 的页面连接记录。
    fn remove(&self, label: &str) -> Option<PageConnectionId> {
        let mut connections = self
            .connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        connections.remove(label)
    }

    // 仅当映射仍指向指定连接时移除，避免旧连接的收尾误删新连接。
    fn remove_if_matches(&self, label: &str, connection_id: PageConnectionId) -> bool {
        let mut connections = self
            .connections
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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
    weblet_plugin_identity(&context.server, &label)?;
    let (connection_id, _tx, mut rx) = context.server.register_connection();
    let previous = app
        .state::<IpcRuntime>()
        .replace(label.clone(), connection_id);
    if let Some(previous) = previous {
        context.server.cleanup_connection(previous);
    }
    let cleanup_app = app.clone();
    let cleanup_label = label.clone();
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
            context.server.cleanup_connection(connection_id);
        }
    });
    Ok(())
}

/// `cogx_eval_script`：Weblet 页面脚本经宿主 WebView 原生求值执行，绕过远程站点 `script-src` 限制。
///
/// 令牌必须属于当前 WebView 对应的 Weblet 插件实例，避免页面其他脚本借道执行任意脚本。
#[tauri::command]
pub async fn cogx_eval_script(
    app: AppHandle,
    webview: Webview,
    script: String,
) -> Result<(), String> {
    let label = webview.label().to_string();
    let context = app.state::<WindowContext>();
    weblet_plugin_identity(&context.server, &label)?;
    webview.eval(script).map_err(|error| error.to_string())
}

// 取当前 WebView 的 Weblet 插件令牌与身份；非 Weblet 或标签不匹配一律拒绝。
fn weblet_plugin_identity(
    server: &ServerState,
    window_label: &str,
) -> Result<
    (
        cogx_core::identity::Token,
        cogx_core::identity::TokenIdentity,
    ),
    String,
> {
    let (token, identity) = server
        .plugin_window_identity(window_label)
        .ok_or_else(|| "weblet window has no plugin instance".to_string())?;
    if !weblet_eval_allowed(Some(&identity), window_label) {
        return Err("window is not a weblet plugin".to_string());
    }
    Ok((token, identity))
}

// 校验脚本求值身份：必须是插件实例、窗口标签匹配且承载在 Weblet 窗口内。
fn weblet_eval_allowed(
    identity: Option<&cogx_core::identity::TokenIdentity>,
    window_label: &str,
) -> bool {
    let Some(identity) = identity else {
        return false;
    };
    identity.is_plugin()
        && identity.window_label.as_deref() == Some(window_label)
        && cogx_core::address::is_weblet_label(window_label)
}

/// `cogx_ipc`：接收一帧二进制请求，复用统一分发后返回编码好的二进制响应帧。
#[tauri::command]
pub async fn cogx_ipc(
    app: AppHandle,
    webview: Webview,
    request: Request<'_>,
) -> Result<Response, String> {
    let body = match request.body() {
        InvokeBody::Raw(bytes) => bytes.clone(),
        _ => return Err("ipc payload must be binary".to_string()),
    };
    let label = webview.label().to_string();
    let connection_id = app
        .state::<IpcRuntime>()
        .connection_id(&label)
        .ok_or_else(|| "ipc channel is not open".to_string())?;
    let (token, server) = {
        let context = app.state::<WindowContext>();
        let (token, _identity) = weblet_plugin_identity(&context.server, &label)?;
        (token, Arc::clone(&context.server))
    };
    let response =
        dispatch::process_binary_request(&server, connection_id, body, "ipc", Some(token))
            .await
            .ok_or_else(|| "invalid ipc frame".to_string())?;
    Ok(Response::new(response))
}

/// 窗口销毁时清理 Weblet 的 IPC 连接映射与页面连接。
pub(crate) fn cleanup_weblet(app: &AppHandle, label: &str) {
    let Some(runtime) = app.try_state::<IpcRuntime>() else {
        return;
    };
    let Some(connection_id) = runtime.remove(label) else {
        return;
    };
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.cleanup_connection(connection_id);
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::IpcRuntime;
    use super::weblet_eval_allowed;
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

    // 覆盖：脚本求值只接受匹配 Weblet 窗口标签的插件令牌。
    #[test]
    fn weblet_eval_requires_matching_plugin_window() -> anyhow::Result<()> {
        let identity = TokenIdentity::plugin(
            WorkspaceId::parse("w-00")?,
            SourceId::local(),
            PluginName::parse("site")?,
            PluginMode::Solo,
            "weblet-w-00-local-site".to_string(),
        );
        assert!(weblet_eval_allowed(
            Some(&identity),
            "weblet-w-00-local-site"
        ));
        assert!(!weblet_eval_allowed(
            Some(&identity),
            "solo-w-00-local-site"
        ));
        assert!(!weblet_eval_allowed(None, "weblet-w-00-site"));
        Ok(())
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
}
