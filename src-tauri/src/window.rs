//! 宿主窗口层：控制中心、工作区主窗与 Solo 插件窗口的统一创建、关闭与状态维护。
//!
//! 窗口只在服务启动并拿到端口后创建；宿主窗口落在 `cogx.localhost`，Solo 窗口落在插件域。

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

use cogx_core::MonitorRect;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginName;
use cogx_core::contract::SoloMeta;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::DIALOG_DOMAIN;
use cogx_core::identity::HOST_DOMAIN;
use cogx_core::identity::WindowKind;
use cogx_core::window_state::SoloSizeConstraints;
use cogx_core::window_state::SoloWindowState;
use cogx_core::window_state::load_solo_state;
use cogx_core::window_state::save_solo_state;
use tauri::AppHandle;
use tauri::Manager;
use tauri::Monitor;
use tauri::WebviewUrl;
use tauri::WebviewWindow;
use tauri::WebviewWindowBuilder;
use tauri::WindowEvent;

use crate::state::ServerState;

/// 宿主窗口操作请求：由宿主 API、托盘与启动流程发出，窗口层异步消费。
#[derive(Debug, Clone, PartialEq)]
pub enum WindowRequest {
    /// 打开（或聚焦）指定工作区的主窗。
    OpenWorkspace {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 工作区名称。
        name: String,
    },
    /// 关闭指定工作区的主窗。
    CloseWorkspace {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
    },
    /// 打开（或聚焦）Solo 插件独立窗口。
    OpenSolo {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 插件标识。
        plugin_id: PluginId,
        /// 插件名，用于生成窗口标签。
        plugin_name: PluginName,
        /// 插件域（窗口 URL 的主机名）。
        domain: String,
        /// 窗口标题。
        title: String,
        /// 工作区根目录，用于读写 `.cogx/state/<plugin_id>.json`。
        workspace_root: PathBuf,
        /// 首次启动的尺寸与外观预设。
        solo: SoloMeta,
    },
    /// 关闭指定插件域的 Solo 窗口。
    CloseSolo {
        /// 插件域。
        domain: String,
    },
    /// 请求窗口层对指定标签的窗口调用系统拖动。
    StartDragging {
        /// 目标窗口标签（仅 Solo 窗口会收到）。
        window_label: String,
    },
    /// 打开一张通知卡窗。
    OpenNotification {
        /// 通知编号，同时用于记录定位与窗口标签。
        notification_id: String,
        /// 发出通知的工作区。
        workspace_id: WorkspaceId,
        /// 发出通知的插件。
        plugin_id: PluginId,
        /// 通知标题（插件决定）。
        title: String,
        /// 通知正文（插件决定）。
        body: String,
        /// 宿主追加的来源标注（工作区 + 插件）。
        source_label: String,
    },
    /// 关闭指定通知卡窗。
    CloseNotification {
        /// 通知编号。
        notification_id: String,
    },
    /// 打开确认浮窗并等待用户应答。
    OpenConfirm {
        /// 确认请求编号。
        request_id: String,
        /// 发起确认的工作区。
        workspace_id: WorkspaceId,
        /// 发起确认的插件。
        plugin_id: PluginId,
        /// 弹窗标题（插件决定）。
        title: String,
        /// 弹窗正文（插件决定）。
        message: String,
        /// 确认按钮文案。
        confirm_text: String,
        /// 取消按钮文案。
        cancel_text: String,
        /// 右下角来源标注（工作区 + 插件）。
        source_label: String,
    },
    /// 关闭指定确认浮窗。
    CloseConfirm {
        /// 确认请求编号。
        request_id: String,
    },
    /// 聚焦发出通知的插件窗口；插件未运行时不创建新窗口。
    FocusPlugin {
        /// 所属工作区。
        workspace_id: WorkspaceId,
        /// 插件标识。
        plugin_id: PluginId,
        /// 插件域，用于查找 Solo 窗口。
        domain: String,
    },
    /// 打开指定窗口当前 Webview 的开发人员工具。
    OpenDevTools {
        /// 目标窗口标签。
        window_label: String,
    },
}

/// Solo 窗口运行时登记条目：窗口层与托盘共享。
#[derive(Debug, Clone)]
pub struct SoloWindowEntry {
    /// 插件域，作为登记表键。
    pub domain: String,
    /// 窗口标签 `solo-<工作区短ID>-<插件名>`。
    pub label: String,
    /// 所属工作区。
    pub workspace_id: WorkspaceId,
    /// 插件标识，决定状态文件名。
    pub plugin_id: PluginId,
    /// 工作区根目录，状态文件落在这里。
    pub workspace_root: PathBuf,
    /// 窗口标题。
    pub title: String,
    /// 当前是否置顶。
    pub always_on_top: bool,
    /// 当前是否鼠标穿透。
    pub click_through: bool,
    /// 当前是否显示（托盘显示/隐藏切换记录）。
    pub visible: bool,
}

/// 窗口层共享上下文：端口、服务状态与 Solo 窗口登记表。
pub struct WindowContext {
    /// 本地服务端口。
    pub port: u16,
    /// 服务端共享状态，用于终止插件实例与读取工作区登记表。
    pub server: Arc<ServerState>,
    /// 按插件域索引的 Solo 窗口登记表。
    pub solos: Mutex<HashMap<String, SoloWindowEntry>>,
}

impl WindowContext {
    /// 创建窗口上下文；由 `lib.rs` 启动后托管给 Tauri。
    pub fn new(port: u16, server: Arc<ServerState>) -> Self {
        Self {
            port,
            server,
            solos: Mutex::new(HashMap::new()),
        }
    }
}

/// 控制中心窗口标签。
pub const CONTROL_WINDOW_LABEL: &str = "control";

/// 控制中心页面地址。
pub fn control_url(port: u16) -> String {
    format!("http://{HOST_DOMAIN}:{port}/control.html")
}

/// 工作区主窗标签：`workspace-<短ID>`，与实例记录的窗口标签保持一致。
pub fn workspace_label(workspace_id: &WorkspaceId) -> String {
    format!("workspace-{}", workspace_id.as_str())
}

/// 工作区主窗页面地址：落在 `<短ID>.localhost`，查询串带工作区短 ID 与窗口标签。
pub fn workspace_url(port: u16, workspace_id: &WorkspaceId) -> String {
    format!(
        "http://{id}.localhost:{port}/workspace.html?workspace={id}&window_label={label}",
        id = workspace_id.as_str(),
        label = workspace_label(workspace_id),
    )
}

/// Solo 窗口标签：`solo-<工作区短ID>-<插件名>`，只用安全字符保证跨平台可用。
pub fn solo_window_label(workspace_id: &WorkspaceId, plugin_name: &PluginName) -> String {
    format!("solo-{}-{}", workspace_id.as_str(), plugin_name.as_str())
}

/// Solo 窗口加载地址：插件域根路径。
pub fn solo_url(port: u16, domain: &str) -> String {
    format!("http://{domain}:{port}/")
}

/// 通知卡窗标签：`notify-<通知编号>`。
pub fn notification_window_label(notification_id: &str) -> String {
    format!("notify-{notification_id}")
}

/// 确认浮窗标签：`confirm-<请求编号>`。
pub fn confirm_window_label(request_id: &str) -> String {
    format!("confirm-{request_id}")
}

// 组装带查询参数的宿主页面地址；参数统一交给 URL 库编码。
fn build_page_url(
    host: &str,
    port: u16,
    path: &str,
    pairs: &[(&str, &str)],
) -> anyhow::Result<tauri::Url> {
    let mut url = format!("http://{host}:{port}{path}")
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid host page url: {error}"))?;
    {
        let mut query = url.query_pairs_mut();
        for (key, value) in pairs {
            query.append_pair(key, value);
        }
    }
    Ok(url)
}

// 在宿主窗口中创建一张通知卡：无边框、置顶、不抢焦点并叠在右下角；归属控制中心 dialog 子域。
#[allow(clippy::too_many_arguments)]
fn ensure_notification_window(
    app: &AppHandle,
    port: u16,
    notification_id: &str,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    title: &str,
    body: &str,
    source_label: &str,
) -> anyhow::Result<()> {
    let label = notification_window_label(notification_id);
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.ensure_host_window_token(
            &label,
            WindowKind::DialogNotify,
            None,
            Some(notification_id.to_string()),
        )?;
    }
    if app.get_webview_window(&label).is_some() {
        return Ok(());
    }
    let url = build_page_url(
        DIALOG_DOMAIN,
        port,
        "/dialog.html",
        &[
            ("type", "notify"),
            ("window_label", label.as_str()),
            ("id", notification_id),
            ("workspace_id", workspace_id.as_str()),
            ("plugin_id", plugin_id.as_str()),
            ("title", title),
            ("body", body),
            ("source", source_label),
        ],
    )?;
    let (x, y) = next_notification_position(app);
    let window = match WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title("CogX 通知")
        .inner_size(340.0, 96.0)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .focused(false)
        .skip_taskbar(true)
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler()
        .position(x, y)
        .build()
    {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免遗留无主窗口令牌。
            if let Some(context) = app.try_state::<WindowContext>() {
                context.server.revoke_host_window(&label);
            }
            return Err(error.into());
        }
    };
    let app_handle = app.clone();
    let label_owned = label.clone();
    let id_owned = notification_id.to_string();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed)
            && let Some(context) = app_handle.try_state::<WindowContext>()
        {
            context.server.revoke_host_window(&label_owned);
            context.server.forget_notification(&id_owned);
        }
    });
    let _ = window.show();
    Ok(())
}

// 计算下一张通知卡的位置：右下角向上堆叠，已有卡片越多越靠上。
fn next_notification_position(app: &AppHandle) -> (f64, f64) {
    let mut existing = 0usize;
    for label in app.webview_windows().keys() {
        if label.starts_with("notify-") {
            existing += 1;
        }
    }
    let fallback_x = 0.0;
    let fallback_y = 0.0;
    let monitor = match app.primary_monitor() {
        Ok(Some(value)) => value,
        _ => return (fallback_x, fallback_y),
    };
    let scale = monitor.scale_factor();
    if !scale.is_finite() || scale <= 0.0 {
        return (fallback_x, fallback_y);
    }
    let position = monitor.position();
    let size = monitor.size();
    let monitor_x = f64::from(position.x) / scale;
    let monitor_y = f64::from(position.y) / scale;
    let monitor_width = f64::from(size.width) / scale;
    let monitor_height = f64::from(size.height) / scale;
    let card_width = 340.0;
    let card_height = 96.0;
    let x = monitor_x + (monitor_width - card_width - 16.0).max(0.0);
    let y = monitor_y + (monitor_height - card_height - 16.0 - (existing as f64) * 104.0).max(0.0);
    (x, y)
}

// 创建确认浮窗：居中置顶，归属控制中心 dialog 子域；窗口销毁时吊销令牌并把挂起请求按取消处理。
#[allow(clippy::too_many_arguments)]
fn ensure_confirm_window(
    app: &AppHandle,
    port: u16,
    request_id: &str,
    title: &str,
    message: &str,
    confirm_text: &str,
    cancel_text: &str,
    source_label: &str,
) -> anyhow::Result<()> {
    let label = confirm_window_label(request_id);
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.ensure_host_window_token(
            &label,
            WindowKind::DialogConfirm,
            None,
            Some(request_id.to_string()),
        )?;
    }
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let url = build_page_url(
        DIALOG_DOMAIN,
        port,
        "/dialog.html",
        &[
            ("type", "confirm"),
            ("window_label", label.as_str()),
            ("request_id", request_id),
            ("title", title),
            ("message", message),
            ("confirm_text", confirm_text),
            ("cancel_text", cancel_text),
            ("source", source_label),
        ],
    )?;
    let window = match WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title("CogX 确认")
        .inner_size(440.0, 240.0)
        .resizable(false)
        .always_on_top(true)
        .center()
        .focused(true)
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler()
        .build()
    {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免遗留无主窗口令牌。
            if let Some(context) = app.try_state::<WindowContext>() {
                context.server.revoke_host_window(&label);
            }
            return Err(error.into());
        }
    };
    let app_handle = app.clone();
    let request_owned = request_id.to_string();
    let label_owned = label.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            let context = app_handle.state::<WindowContext>();
            context.server.revoke_host_window(&label_owned);
            context.server.cancel_pending_confirm(&request_owned);
        }
    });
    let _ = window.set_focus();
    Ok(())
}

// 创建或聚焦控制中心窗口；被托盘隐藏时重新显示并聚焦。
pub fn ensure_control_window(app: &AppHandle, port: u16) -> anyhow::Result<()> {
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.ensure_host_window_token(
            CONTROL_WINDOW_LABEL,
            WindowKind::Control,
            None,
            None,
        )?;
    }
    if let Some(window) = app.get_webview_window(CONTROL_WINDOW_LABEL) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }
    let window = match build_host_window(
        app,
        CONTROL_WINDOW_LABEL,
        &control_url(port),
        "CogX 控制中心",
        1000.0,
        700.0,
    ) {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌。
            if let Some(context) = app.try_state::<WindowContext>() {
                context.server.revoke_host_window(CONTROL_WINDOW_LABEL);
            }
            return Err(error);
        }
    };
    attach_control_window_events(app, &window);
    Ok(())
}

// 控制中心窗口销毁即吊销窗口令牌，重新打开时会重新签发。
fn attach_control_window_events(app: &AppHandle, window: &WebviewWindow) {
    let app_handle = app.clone();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Destroyed) {
            return;
        }
        if let Some(context) = app_handle.try_state::<WindowContext>() {
            context.server.revoke_host_window(CONTROL_WINDOW_LABEL);
        }
    });
}

// 创建或聚焦工作区主窗；同短 ID 只保留一个主窗。
pub fn ensure_workspace_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
    name: &str,
) -> anyhow::Result<()> {
    let label = workspace_label(workspace_id);
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.ensure_host_window_token(
            &label,
            WindowKind::Workspace,
            Some(workspace_id.clone()),
            None,
        )?;
    }
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }
    let title = format!("CogX · {name} ({})", workspace_id.as_str());
    let window = match build_host_window(
        app,
        &label,
        &workspace_url(port, workspace_id),
        &title,
        1120.0,
        760.0,
    ) {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免工作区被误判为仍有存活窗口。
            if let Some(context) = app.try_state::<WindowContext>() {
                context.server.revoke_host_window(&label);
            }
            return Err(error);
        }
    };
    attach_workspace_window_events(app, &window, workspace_id, &label);
    Ok(())
}

// 工作区主窗销毁事件：绑定窗口令牌吊销、Dock 实例终止与空闲自动卸载。
fn attach_workspace_window_events(
    app: &AppHandle,
    window: &WebviewWindow,
    workspace_id: &WorkspaceId,
    label: &str,
) {
    let app_handle = app.clone();
    let workspace_owned = workspace_id.clone();
    let label_owned = label.to_string();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Destroyed) {
            return;
        }
        handle_workspace_window_destroyed(&app_handle, &workspace_owned, &label_owned);
    });
}

// 工作区主窗关闭后的收尾：吊销令牌、终止该窗口承载的 Dock 实例；无剩余窗口与实例时自动卸载工作区。
fn handle_workspace_window_destroyed(app: &AppHandle, workspace_id: &WorkspaceId, label: &str) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let server = Arc::clone(&context.server);
    server.revoke_host_window(label);
    let terminated = server.terminate_instances_in_window(workspace_id, label);
    server.unload_workspace_if_idle(workspace_id);
    if terminated > 0 {
        server.notify_plugins_changed(workspace_id);
    }
    crate::tray::refresh_menu(app);
}

// 关闭工作区主窗；主窗关闭不等于结束工作区，实例仍由服务端状态托管。
pub fn close_workspace_window(app: &AppHandle, workspace_id: &WorkspaceId) {
    let label = workspace_label(workspace_id);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.close();
    }
}

// 按请求执行窗口操作；创建失败只记录终端错误，不中断服务。
pub fn handle_window_request(app: &AppHandle, request: WindowRequest) {
    match request {
        WindowRequest::OpenWorkspace { workspace_id, name } => {
            let port = current_port(app);
            if let Err(error) = ensure_workspace_window(app, port, &workspace_id, &name) {
                eprintln!("[cogx] failed to open workspace window: {error}");
            }
            crate::tray::refresh_menu(app);
        }
        WindowRequest::CloseWorkspace { workspace_id } => {
            close_workspace_window(app, &workspace_id);
            crate::tray::refresh_menu(app);
        }
        WindowRequest::OpenSolo {
            workspace_id,
            plugin_id,
            plugin_name,
            domain,
            title,
            workspace_root,
            solo,
        } => {
            let port = current_port(app);
            let open = SoloOpenRequest {
                workspace_id,
                plugin_id,
                plugin_name,
                domain,
                title,
                workspace_root,
                solo,
            };
            if let Err(error) = ensure_solo_window(app, port, open) {
                eprintln!("[cogx] failed to open solo window: {error}");
            }
            crate::tray::refresh_menu(app);
        }
        WindowRequest::CloseSolo { domain } => {
            close_solo_window(app, &domain);
            crate::tray::refresh_menu(app);
        }
        WindowRequest::StartDragging { window_label } => {
            if let Some(window) = app.get_webview_window(&window_label) {
                let _ = window.start_dragging();
            }
        }
        WindowRequest::OpenNotification {
            notification_id,
            workspace_id,
            plugin_id,
            title,
            body,
            source_label,
        } => {
            let port = current_port(app);
            if let Err(error) = ensure_notification_window(
                app,
                port,
                &notification_id,
                &workspace_id,
                &plugin_id,
                &title,
                &body,
                &source_label,
            ) {
                eprintln!("[cogx] failed to open notification window: {error}");
            }
        }
        WindowRequest::CloseNotification { notification_id } => {
            let label = notification_window_label(&notification_id);
            if let Some(window) = app.get_webview_window(&label) {
                let _ = window.close();
            }
        }
        WindowRequest::OpenConfirm {
            request_id,
            workspace_id: _,
            plugin_id: _,
            title,
            message,
            confirm_text,
            cancel_text,
            source_label,
        } => {
            let port = current_port(app);
            if let Err(error) = ensure_confirm_window(
                app,
                port,
                &request_id,
                &title,
                &message,
                &confirm_text,
                &cancel_text,
                &source_label,
            ) {
                eprintln!("[cogx] failed to open confirm window: {error}");
                // 窗口创建失败时按取消处理，避免插件请求永久挂起。
                let context = app.state::<WindowContext>();
                context.server.cancel_pending_confirm(&request_id);
            }
        }
        WindowRequest::CloseConfirm { request_id } => {
            let label = confirm_window_label(&request_id);
            if let Some(window) = app.get_webview_window(&label) {
                let _ = window.close();
            }
        }
        WindowRequest::FocusPlugin {
            workspace_id,
            plugin_id: _,
            domain,
        } => {
            focus_plugin_window(app, &workspace_id, &domain);
        }
        WindowRequest::OpenDevTools { window_label } => {
            if let Some(window) = app.get_webview_window(&window_label) {
                window.open_devtools();
            }
        }
    }
}

// 聚焦插件窗口：优先 Solo 小窗，否则聚焦工作区主窗；窗口不存在时不新建。
fn focus_plugin_window(app: &AppHandle, workspace_id: &WorkspaceId, domain: &str) {
    let solo_label = match app.try_state::<WindowContext>() {
        Some(context) => {
            let solos = match context.solos.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            solos.get(domain).map(|entry| entry.label.clone())
        }
        None => None,
    };
    if let Some(label) = solo_label
        && let Some(window) = app.get_webview_window(&label)
    {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    let label = workspace_label(workspace_id);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

// 读取窗口上下文里的服务端口；上下文缺失时返回 0（仅测试环境）。
fn current_port(app: &AppHandle) -> u16 {
    match app.try_state::<WindowContext>() {
        Some(context) => context.port,
        None => 0,
    }
}

// Solo 窗口打开所需参数集合。
struct SoloOpenRequest {
    workspace_id: WorkspaceId,
    plugin_id: PluginId,
    plugin_name: PluginName,
    domain: String,
    title: String,
    workspace_root: PathBuf,
    solo: SoloMeta,
}

// 创建或聚焦 Solo 独立窗口：恢复状态、出屏收回、置顶/穿透与事件持久化。
fn ensure_solo_window(app: &AppHandle, port: u16, request: SoloOpenRequest) -> anyhow::Result<()> {
    let label = solo_window_label(&request.workspace_id, &request.plugin_name);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.show();
        let _ = window.set_focus();
        let context = app.state::<WindowContext>();
        if let Ok(mut solos) = context.solos.lock()
            && let Some(entry) = solos.get_mut(&request.domain)
        {
            entry.visible = true;
        }
        return Ok(());
    }
    let monitors = collect_monitor_rects(app);
    let constraints = SoloSizeConstraints::from_meta(&request.solo);
    let loaded = load_solo_state(&request.workspace_root, &request.plugin_id);
    let had_saved_state = loaded.is_some();
    let mut state = match loaded {
        Some(value) => value,
        None => SoloWindowState::initial(&request.solo, &monitors),
    };
    let fitted = state.fit_to_monitors(&constraints, &monitors);
    let url = solo_url(port, &request.domain)
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid solo window url: {error}"))?;
    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(request.title.clone())
        .inner_size(state.width, state.height)
        .min_inner_size(constraints.min_width, constraints.min_height)
        .position(state.x, state.y)
        .decorations(request.solo.frame)
        .transparent(request.solo.transparent)
        .always_on_top(state.always_on_top)
        .browser_accelerator_keys(false)
        .disable_drag_drop_handler()
        .build()?;
    if state.click_through {
        let _ = window.set_ignore_cursor_events(true);
    }
    let entry = SoloWindowEntry {
        domain: request.domain.clone(),
        label: label.clone(),
        workspace_id: request.workspace_id.clone(),
        plugin_id: request.plugin_id.clone(),
        workspace_root: request.workspace_root.clone(),
        title: request.title.clone(),
        always_on_top: state.always_on_top,
        click_through: state.click_through,
        visible: true,
    };
    {
        let context = app.state::<WindowContext>();
        let mut solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        solos.insert(request.domain.clone(), entry);
    }
    // 首次创建或被收回屏内时立即写回规整后的状态。
    if !had_saved_state || fitted {
        save_entry_state(app, &request.domain);
    }
    attach_solo_events(app, &window, &request.domain);
    let _ = window.set_focus();
    Ok(())
}

// 监听 Solo 窗口移动/缩放并节流落盘，关闭时最终保存并终止实例。
fn attach_solo_events(app: &AppHandle, window: &WebviewWindow, domain: &str) {
    let app_handle = app.clone();
    let domain_owned = domain.to_string();
    let last_save = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(10)));
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            let mut last = match last_save.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            if last.elapsed() >= Duration::from_millis(300) {
                *last = Instant::now();
                save_entry_state(&app_handle, &domain_owned);
            }
        }
        WindowEvent::CloseRequested { .. } => {
            save_entry_state(&app_handle, &domain_owned);
        }
        WindowEvent::Destroyed => {
            save_entry_state(&app_handle, &domain_owned);
            cleanup_solo_window(&app_handle, &domain_owned);
        }
        _ => {}
    });
}

// 关闭指定插件域的 Solo 窗口；窗口不存在时直接清理登记。
pub(crate) fn close_solo_window(app: &AppHandle, domain: &str) {
    let label = {
        let context = app.state::<WindowContext>();
        let solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match solos.get(domain) {
            Some(entry) => entry.label.clone(),
            None => return,
        }
    };
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.close();
    } else {
        cleanup_solo_window(app, domain);
    }
}

// 窗口销毁后的收尾：移除登记、终止运行实例并通知宿主前端刷新。
fn cleanup_solo_window(app: &AppHandle, domain: &str) {
    let removed = {
        let context = app.state::<WindowContext>();
        let mut solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        solos.remove(domain)
    };
    if let Some(entry) = removed {
        let context = app.state::<WindowContext>();
        context
            .server
            .terminate_instance(domain, None, false, |_| {});
        context.server.notify_plugins_changed(&entry.workspace_id);
        context.server.logger.log_system(
            "info",
            Some(&entry.workspace_id),
            Some(&entry.plugin_id),
            "window.solo",
            "CLOSED",
            Some(entry.domain.as_str()),
        );
    }
}

// 把当前窗口几何与登记标记写回 `.cogx/state/<plugin_id>.json`，失败只记录到终端。
pub(crate) fn save_entry_state(app: &AppHandle, domain: &str) -> bool {
    let entry = {
        let context = app.state::<WindowContext>();
        let solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match solos.get(domain) {
            Some(value) => value.clone(),
            None => return false,
        }
    };
    let Some(window) = app.get_webview_window(&entry.label) else {
        return false;
    };
    let Some(state) = window_state(&window, &entry) else {
        return false;
    };
    match save_solo_state(&entry.workspace_root, &entry.plugin_id, &state) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("[cogx] failed to save solo window state: {error}");
            false
        }
    }
}

// 从真实窗口读取几何并合入登记标记；读取失败返回 None。
fn window_state(window: &WebviewWindow, entry: &SoloWindowEntry) -> Option<SoloWindowState> {
    let scale = window.scale_factor().ok()?;
    let position = window.outer_position().ok()?;
    let size = window.inner_size().ok()?;
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    Some(SoloWindowState {
        x: f64::from(position.x) / scale,
        y: f64::from(position.y) / scale,
        width: f64::from(size.width) / scale,
        height: f64::from(size.height) / scale,
        always_on_top: entry.always_on_top,
        click_through: entry.click_through,
    })
}

// 收集全部显示器可用区域并换算成逻辑像素坐标。
fn collect_monitor_rects(app: &AppHandle) -> Vec<MonitorRect> {
    let monitors = match app.available_monitors() {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let mut rects: Vec<MonitorRect> = Vec::new();
    for monitor in monitors {
        rects.push(monitor_to_rect(&monitor));
    }
    rects
}

// 单个显示器从物理像素换算到逻辑像素。
fn monitor_to_rect(monitor: &Monitor) -> MonitorRect {
    let scale = monitor.scale_factor();
    let position = monitor.position();
    let size = monitor.size();
    if !scale.is_finite() || scale <= 0.0 {
        return MonitorRect {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
        };
    }
    MonitorRect {
        x: f64::from(position.x) / scale,
        y: f64::from(position.y) / scale,
        width: f64::from(size.width) / scale,
        height: f64::from(size.height) / scale,
    }
}

// 统一宿主窗口配置：外链到本地服务，尺寸与标题由调用方指定。
fn build_host_window(
    app: &AppHandle,
    label: &str,
    url: &str,
    title: &str,
    width: f64,
    height: f64,
) -> anyhow::Result<WebviewWindow> {
    let parsed = url
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid window url {url}: {error}"))?;
    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::External(parsed))
        .title(title)
        .inner_size(width, height)
        .browser_accelerator_keys(false)
        // 关闭 Tauri 系统拖放接管，页面内原生 HTML5 拖放（导入 zip/文件夹）才能在所有平台生效。
        .disable_drag_drop_handler()
        .build()?;
    let _ = window.set_focus();
    Ok(window)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::control_url;
    use super::solo_url;
    use super::solo_window_label;
    use super::workspace_label;
    use super::workspace_url;
    use cogx_core::contract::PluginName;
    use cogx_core::contract::WorkspaceId;
    use cogx_core::identity::DIALOG_DOMAIN;

    // 覆盖：控制中心与工作区主窗地址、标签符合约定，工作区落在自身短 ID 域并带窗口标签。
    #[test]
    fn builds_host_window_urls_and_labels() -> anyhow::Result<()> {
        assert_eq!(
            control_url(51234),
            "http://cogx.localhost:51234/control.html"
        );
        let workspace_id = WorkspaceId::parse("w-00")?;
        assert_eq!(workspace_label(&workspace_id), "workspace-w-00");
        assert_eq!(
            workspace_url(51234, &workspace_id),
            "http://w-00.localhost:51234/workspace.html?workspace=w-00&window_label=workspace-w-00"
        );
        Ok(())
    }

    // 覆盖：通知与确认落在 dialog.cogx.localhost，共用 dialog.html 并以 type 区分且参数正确编码。
    #[test]
    fn builds_dialog_urls_with_type_query() -> anyhow::Result<()> {
        let notify = super::build_page_url(
            DIALOG_DOMAIN,
            51234,
            "/dialog.html",
            &[("type", "notify"), ("id", "n-1"), ("title", "a b")],
        )?;
        assert_eq!(notify.host_str(), Some("dialog.cogx.localhost"));
        let pairs: Vec<(String, String)> = notify
            .query_pairs()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
        assert!(pairs.contains(&("type".to_string(), "notify".to_string())));
        assert!(pairs.contains(&("title".to_string(), "a b".to_string())));
        let confirm = super::build_page_url(
            DIALOG_DOMAIN,
            51234,
            "/dialog.html",
            &[("type", "confirm"), ("request_id", "n-2")],
        )?;
        assert!(confirm.as_str().contains("type=confirm"));
        Ok(())
    }

    // 覆盖：Solo 窗口标签只用安全字符，URL 指向插件域根路径。
    #[test]
    fn builds_solo_window_label_and_url() -> anyhow::Result<()> {
        let workspace_id = WorkspaceId::parse("w-00")?;
        let plugin_name = PluginName::parse("desk-pet")?;
        assert_eq!(
            solo_window_label(&workspace_id, &plugin_name),
            "solo-w-00-desk-pet"
        );
        assert_eq!(
            solo_url(51234, "desk-pet.local.w-00"),
            "http://desk-pet.local.w-00:51234/"
        );
        Ok(())
    }
}
