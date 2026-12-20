//! 宿主窗口层：控制中心、工作区主窗、通知/确认浮窗与 Solo 插件窗口的统一创建、关闭与状态维护。
//!
//! 窗口只在服务启动并拿到端口后创建；各窗口域与标签规则统一在核心层 `cogx_core::address`。

mod appearance;
mod dialog;
mod dock;
mod geometry;
mod host;
mod presets;
mod solo;
mod weblet;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;

use cogx_core::contract::PluginFault;
use cogx_core::contract::PluginFaultKind;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginName;
use cogx_core::contract::PresetId;
use cogx_core::contract::SoloMeta;
use cogx_core::contract::UiLabels;
use cogx_core::contract::WebletMeta;
use cogx_core::contract::WorkspaceId;
use tauri::AppHandle;
use tauri::Manager;
use tauri_plugin_opener::OpenerExt;

use crate::state::ServerState;
use dialog::ensure_confirm_window;
use dialog::ensure_notification_window;
use dock::ensure_dock_window;
pub use host::close_workspace_window;
pub use host::ensure_control_window;
pub use host::ensure_workspace_window;
use presets::ensure_presets_window;
use solo::SoloOpenRequest;
pub use solo::SoloWindowEntry;
pub(crate) use solo::apply_solo_appearance;
pub(crate) use solo::center_solo_window;
pub(crate) use solo::close_solo_window;
use solo::ensure_solo_window;
pub(crate) use solo::is_solo_devtools_open;
pub(crate) use solo::live_solo_state;
pub(crate) use solo::save_entry_state;
pub(crate) use solo::set_solo_devtools;

pub(crate) use cogx_core::address::weblet_window_label;
pub use cogx_core::address::{
    CONTROL_WINDOW_LABEL, confirm_window_label, control_url, dock_window_label, dock_window_url,
    fault_window_label, notification_window_label, preset_window_label, preset_window_url,
    solo_url, solo_window_label, workspace_label, workspace_url,
};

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
        /// Weblet 声明；为空表示普通 Solo 窗口。
        weblet: Option<WebletMeta>,
    },
    /// 关闭指定插件域的 Solo 窗口。
    CloseSolo {
        /// 插件域。
        domain: String,
    },
    /// 打开（或聚焦）独立分屏预设窗口。
    OpenPresets {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 预设短 ID。
        preset_id: PresetId,
        /// 窗口标题使用的预设名称。
        title: String,
    },
    /// 关闭指定独立分屏预设窗口。
    ClosePresets {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 预设短 ID。
        preset_id: PresetId,
    },
    /// 打开（或聚焦）独立 Dock 窗口。
    OpenDock {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
    },
    /// 关闭独立 Dock 窗口。
    CloseDock {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
    },
    /// 聚焦分屏预设：独立窗聚焦窗口，寄生窗聚焦主窗并推送切视图事件。
    FocusPreset {
        /// 工作区短 ID。
        workspace_id: WorkspaceId,
        /// 预设短 ID。
        preset_id: PresetId,
    },
    /// 用系统浏览器打开已校验的外部地址。
    OpenExternalUrl {
        /// 已校验的 http/https 地址。
        url: String,
    },
    /// 聚焦控制中心并定位工作区插件面板。
    OpenControlSettings {
        /// 目标工作区短 ID。
        workspace_id: WorkspaceId,
        /// 目标插件标识。
        plugin_id: PluginId,
        /// 目标面板：`permissions` 或 `config`。
        panel: String,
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
    /// 关闭指定故障弹窗。
    CloseFaultDialog {
        /// 故障弹窗编号。
        fault_id: String,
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

    /// 按插件域查询 Solo 窗口标签；登记表未命中时返回 None。
    pub(crate) fn solo_label(&self, domain: &str) -> Option<String> {
        let solos = match self.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        solos.get(domain).map(|entry| entry.label.clone())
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
            weblet,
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
                weblet,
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
        WindowRequest::OpenPresets {
            workspace_id,
            preset_id,
            title,
        } => {
            let port = current_port(app);
            if let Err(error) = ensure_presets_window(app, port, &workspace_id, &preset_id, &title)
            {
                eprintln!("[cogx] failed to open preset window: {error}");
            }
            crate::tray::refresh_menu(app);
        }
        WindowRequest::ClosePresets {
            workspace_id,
            preset_id,
        } => {
            let label = preset_window_label(&workspace_id, &preset_id);
            if let Some(window) = app.get_webview_window(&label) {
                let _ = window.close();
            }
        }
        WindowRequest::OpenDock { workspace_id } => {
            let port = current_port(app);
            if let Err(error) = ensure_dock_window(app, port, &workspace_id) {
                eprintln!("[cogx] failed to open dock window: {error}");
            }
            crate::tray::refresh_menu(app);
        }
        WindowRequest::CloseDock { workspace_id } => {
            let label = dock_window_label(&workspace_id);
            if let Some(window) = app.get_webview_window(&label) {
                let _ = window.close();
            }
        }
        WindowRequest::FocusPreset {
            workspace_id,
            preset_id,
        } => {
            focus_preset_window(app, &workspace_id, &preset_id);
        }
        WindowRequest::OpenExternalUrl { url } => {
            if let Err(error) = app.opener().open_url(url, None::<&str>) {
                eprintln!("[cogx] failed to open external url: {error}");
            }
        }
        WindowRequest::OpenControlSettings { .. } => {
            let port = current_port(app);
            if let Err(error) = ensure_control_window(app, port) {
                eprintln!("[cogx] failed to open control window: {error}");
            }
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
        WindowRequest::CloseFaultDialog { fault_id } => {
            let label = fault_window_label(&fault_id);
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
                #[cfg(debug_assertions)]
                window.open_devtools();
                #[cfg(not(debug_assertions))]
                {
                    let _ = &window;
                    eprintln!("[cogx] devtools are unavailable in release builds");
                }
            }
        }
    }
}

/// 收到插件故障后弹出故障窗；同一插件同类型故障已有挂起弹窗时不再重复创建。
pub fn open_fault_dialog(app: &AppHandle, fault: PluginFault) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    if context.server.has_pending_fault(&fault) {
        return;
    }
    let fault_id = context.server.next_notification_id();
    let kind_text = match fault.kind {
        PluginFaultKind::ReadyTimeout => "ready_timeout",
        PluginFaultKind::PageStateTimeout => "page_state_timeout",
    };
    let plugin_id = fault.plugin_id.as_str().to_string();
    let detail = fault.message.clone();
    let source_label = format!(
        "{} · {}",
        context.server.workspace_display_name(&fault.workspace_id),
        plugin_id
    );
    context.server.remember_fault(fault_id.clone(), fault);
    let port = context.port;
    if let Err(error) = dialog::ensure_fault_window(
        app,
        port,
        &fault_id,
        kind_text,
        &plugin_id,
        &detail,
        &source_label,
    ) {
        context.server.forget_fault(&fault_id);
        eprintln!("[cogx] failed to open fault dialog: {error}");
    }
}

// 聚焦分屏预设：独立预设窗聚焦自身，寄生在主窗的预设聚焦主窗并推送切视图事件。
fn focus_preset_window(app: &AppHandle, workspace_id: &WorkspaceId, preset_id: &PresetId) {
    let preset_label = preset_window_label(workspace_id, preset_id);
    if let Some(window) = app.get_webview_window(&preset_label) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.notify_preset_focus(workspace_id, preset_id);
    }
    let workspace_window = workspace_label(workspace_id);
    if let Some(window) = app.get_webview_window(&workspace_window) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

// 聚焦插件窗口：优先 Solo 小窗，否则聚焦工作区主窗；窗口不存在时不新建。
fn focus_plugin_window(app: &AppHandle, workspace_id: &WorkspaceId, domain: &str) {
    let solo_label = match app.try_state::<WindowContext>() {
        Some(context) => context.solo_label(domain),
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

/// 读取前端下发的原生界面文案；无窗口上下文时返回默认兜底文案。
pub(crate) fn current_ui_labels(app: &AppHandle) -> UiLabels {
    match app.try_state::<WindowContext>() {
        Some(context) => context.server.ui_labels(),
        None => UiLabels::default(),
    }
}

/// 按最新文案刷新 Rust 创建的窗口标题（控制中心、程序坞与三个 dialog 浮窗）。
pub fn apply_ui_labels(app: &AppHandle) {
    let labels = current_ui_labels(app);
    for (label, window) in app.webview_windows() {
        let title = if label == CONTROL_WINDOW_LABEL {
            labels.control_window_title.as_str()
        } else if label.starts_with("dock-") {
            labels.dock_window_title.as_str()
        } else if label.starts_with("notify-") {
            labels.notify_window_title.as_str()
        } else if label.starts_with("confirm-") {
            labels.confirm_window_title.as_str()
        } else if label.starts_with("fault-") {
            labels.fault_window_title.as_str()
        } else {
            continue;
        };
        let _ = window.set_title(title);
    }
}
