//! 宿主窗口层：控制中心、工作区主窗、通知/确认浮窗与 Solo 插件窗口的统一创建、关闭与状态维护。
//!
//! 窗口只在服务启动并拿到端口后创建；各窗口域与标签规则统一在核心层 `cogx_core::address`。

mod appearance;
mod dialog;
mod dock;
mod geometry;
mod host;
mod port;
mod presets;
mod request;
mod solo;
mod wallpaper;
mod weblet;

/// 所有可调整大小的独立窗口统一最小宽度（逻辑像素）。
pub(crate) const STANDALONE_WINDOW_MIN_WIDTH: f64 = 360.0;

use std::sync::Arc;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

/// 显示、取消最小化并聚焦指定窗口；窗口已销毁等尽力而为的错误直接忽略。
pub(crate) fn focus_window(window: &tauri::WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

/// 按窗口标签关闭窗口；窗口不存在时忽略。
pub(crate) fn close_window_by_label(app: &AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.close();
    }
}

use cogx_core::contract::InstanceState;
use cogx_core::contract::MainWindowState;
use cogx_core::contract::PluginFault;
use cogx_core::contract::PluginFaultKind;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use tauri::AppHandle;
use tauri::Manager;
use tauri::webview::PageLoadEvent;

use crate::state::ServerState;
pub use host::close_workspace_window;
pub use host::ensure_control_window;
pub use host::ensure_workspace_window;
pub use request::handle_window_request;
pub(crate) use solo::SoloWindowCache;

pub use cogx_core::address::{
    CONTROL_WINDOW_LABEL, confirm_window_label, control_url, dock_window_label, dock_window_url,
    fault_window_label, notification_window_label, preset_window_label, preset_window_url,
    solo_url, solo_window_label, workspace_label, workspace_url,
};
pub use cogx_core::runtime::WindowRequest;
pub use port::TauriWindowPort;

/// 窗口层共享上下文：端口、服务状态与 Solo 窗口运行态缓存。
pub struct WindowContext {
    /// 本地服务端口。
    pub port: u16,
    /// 服务端共享状态；Solo 窗口运行态也存放在其中的内存令牌表条目里。
    pub server: Arc<ServerState>,
    /// 窗口层独占的 Solo/Weblet 运行态与几何缓存，不依赖令牌即可读写。
    solo_windows: SoloWindowCache,
    /// 壁纸窗口标签对应的当前代际，用于忽略旧窗口销毁事件。
    wallpaper_generations: std::sync::Mutex<std::collections::HashMap<String, u64>>,
    /// 壁纸窗口代际自增计数器。
    wallpaper_generation_counter: AtomicU64,
    /// 独立分屏预设窗口标签对应的当前代际，用于忽略旧窗口销毁事件。
    preset_generations: std::sync::Mutex<std::collections::HashMap<String, u64>>,
    /// 独立分屏预设窗口代际自增计数器。
    preset_generation_counter: AtomicU64,
    /// 关闭中旧 Solo 窗口销毁后需要补建的窗口请求：标签 -> (端口, 请求)。
    pending_solo_opens:
        std::sync::Mutex<std::collections::HashMap<String, (u16, solo::SoloOpenRequest)>>,
}

impl WindowContext {
    /// 创建窗口上下文；由 `lib.rs` 启动后托管给 Tauri。
    pub fn new(port: u16, server: Arc<ServerState>) -> Self {
        Self {
            port,
            server,
            solo_windows: SoloWindowCache::default(),
            wallpaper_generations: std::sync::Mutex::new(std::collections::HashMap::new()),
            wallpaper_generation_counter: AtomicU64::new(0),
            preset_generations: std::sync::Mutex::new(std::collections::HashMap::new()),
            preset_generation_counter: AtomicU64::new(0),
            pending_solo_opens: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// 读取 Solo/Weblet 窗口运行态缓存。
    pub(crate) fn solo_windows(&self) -> &SoloWindowCache {
        &self.solo_windows
    }

    /// 为壁纸窗口标签分配新代际并记录。
    pub(crate) fn next_wallpaper_generation(&self, label: &str) -> u64 {
        let generation = self
            .wallpaper_generation_counter
            .fetch_add(1, Ordering::SeqCst)
            + 1;
        {
            let mut guard = cogx_core::lock_recover(&self.wallpaper_generations);
            guard.insert(label.to_string(), generation);
        }
        generation
    }

    /// 判断壁纸窗口标签的销毁事件是否仍属于当前代际；匹配时清理记录。
    pub(crate) fn consume_wallpaper_generation(&self, label: &str, generation: u64) -> bool {
        let mut guard = cogx_core::lock_recover(&self.wallpaper_generations);
        if guard.get(label).copied() == Some(generation) {
            guard.remove(label);
            return true;
        }
        false
    }

    /// 为独立分屏预设窗口标签分配新代际并记录。
    pub(crate) fn next_preset_generation(&self, label: &str) -> u64 {
        let generation = self
            .preset_generation_counter
            .fetch_add(1, Ordering::SeqCst)
            + 1;
        {
            let mut guard = cogx_core::lock_recover(&self.preset_generations);
            guard.insert(label.to_string(), generation);
        }
        generation
    }

    /// 判断独立分屏预设窗口标签的销毁事件是否仍属于当前代际；匹配时清理记录。
    pub(crate) fn consume_preset_generation(&self, label: &str, generation: u64) -> bool {
        let mut guard = cogx_core::lock_recover(&self.preset_generations);
        if guard.get(label).copied() == Some(generation) {
            guard.remove(label);
            return true;
        }
        false
    }

    /// 记录关闭中的旧 Solo 窗口销毁后需要补建的请求。
    pub(crate) fn set_pending_solo_open(
        &self,
        label: &str,
        port: u16,
        request: solo::SoloOpenRequest,
    ) {
        let mut guard = cogx_core::lock_recover(&self.pending_solo_opens);
        guard.insert(label.to_string(), (port, request));
    }

    /// 取出并移除指定标签的待补建 Solo 请求。
    pub(crate) fn take_pending_solo_open(
        &self,
        label: &str,
    ) -> Option<(u16, solo::SoloOpenRequest)> {
        let mut guard = cogx_core::lock_recover(&self.pending_solo_opens);
        guard.remove(label)
    }
}

/// 在后台提交一条 Core 操作；失败写系统日志，不阻塞窗口主线程。
pub(crate) fn spawn_core_task<F>(app: &AppHandle, event: &'static str, job: F)
where
    F: FnOnce(&mut cogx_core::runtime::state::CoreRuntime) + Send + 'static,
{
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let server = Arc::clone(&context.server);
    let core = context.server.core.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = core.call(move |core| job(core)).await {
            crate::state::log_core_call_failure(&server, event, &error);
        }
    });
}

/// 独立 Dock 窗口外观参数：系统标题栏与透明背景。
#[derive(Debug, Clone, Copy)]
pub(super) struct DockWindowOptions {
    /// 是否显示系统标题栏与边框。
    pub titlebar: bool,
    /// 是否启用透明背景与毛玻璃。
    pub transparent: bool,
}

/// 宿主窗口构建参数：统一外链本地服务、禁用浏览器快捷键与系统拖放，并按平台应用外壳。
pub(super) struct HostWindowOptions {
    pub label: String,
    pub url: String,
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub min_size: Option<(f64, f64)>,
    pub placement: Option<MainWindowState>,
    /// 独立 Dock 窗口外观；为空表示普通宿主窗口。
    pub dock: Option<DockWindowOptions>,
}

// 统一创建宿主窗口：有恢复状态时按逻辑坐标还原尺寸位置并最大化，最后应用圆角与焦点。
pub(super) fn build_host_window(
    app: &AppHandle,
    options: HostWindowOptions,
) -> anyhow::Result<tauri::WebviewWindow> {
    let parsed = options
        .url
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid window url {}: {error}", options.url))?;
    let chrome = match options.dock {
        Some(dock) => crate::platform::window::dock_window_chrome(dock.titlebar, dock.transparent),
        None => crate::platform::window::host_window_chrome(),
    };
    let mut builder = tauri::WebviewWindowBuilder::new(
        app,
        options.label.as_str(),
        tauri::WebviewUrl::External(parsed),
    )
    .title(options.title)
    .resizable(true)
    .decorations(chrome.decorations)
    .transparent(chrome.transparent)
    .background_color(chrome.background)
    .browser_accelerator_keys(false)
    .zoom_hotkeys_enabled(false)
    .disable_drag_drop_handler();
    if chrome.transparent {
        builder = builder.no_redirection_bitmap(true);
    }
    if let Some((width, height)) = options.min_size {
        builder = builder.min_inner_size(width, height);
    }
    #[cfg(target_os = "macos")]
    {
        if chrome.overlay_titlebar {
            builder = builder
                .title_bar_style(tauri::TitleBarStyle::Overlay)
                .hidden_title(true);
        }
    }
    if let Some(shadow) = chrome.shadow {
        builder = builder.shadow(shadow);
    }
    match &options.placement {
        Some(state) => {
            builder = builder
                .inner_size(state.w, state.h)
                .position(state.x, state.y);
        }
        None => {
            builder = builder.inner_size(options.width, options.height);
        }
    }
    let window = builder.build()?;
    if options.dock.is_none() {
        crate::platform::window::apply_host_window_corners(&window);
    }
    if let Some(state) = options.placement
        && state.maximized
    {
        let _ = window.maximize();
    }
    let _ = window.set_focus();
    Ok(window)
}

/// 渲染进程崩溃：记录日志、尝试重载对应窗口，并用系统原生提示告知用户。
pub fn handle_renderer_crashed(app: &AppHandle, label: &str) {
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.logger().log_system(
            "error",
            None,
            None,
            "renderer.crash",
            "TERMINATED",
            Some(label),
        );
    }
    let mut detail = label.to_string();
    if let Some(window) = app.get_webview_window(label) {
        if let Err(error) = window.reload() {
            log_failure(
                app,
                "window.renderer_reload",
                format!("failed to reload crashed window {label}: {error}").as_str(),
            );
            detail = format!("{label}: {error}");
        }
    } else {
        detail = format!("{label}: window not found");
    }
    // 同一个渲染进程崩溃会连续通知多个 Webview，5 秒内只弹一次系统提示。
    static LAST_ALERT_MS: AtomicI64 = AtomicI64::new(0);
    let now = cogx_core::time::now_unix_ms();
    let last = LAST_ALERT_MS.load(Ordering::SeqCst);
    if now.saturating_sub(last) < 5_000 {
        return;
    }
    if LAST_ALERT_MS
        .compare_exchange(last, now, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let language = current_language(app);
    let title = crate::i18n::text(language, "renderer.crashedTitle");
    let message = crate::i18n::text_with(
        language,
        "renderer.crashedMessage",
        &[("detail", detail.as_str())],
    );
    let _ =
        crate::platform::prompt::show_native_alert(app, title.as_str(), message.as_str(), "error");
}

/// 处理一次页面加载事件：每次事件递增代际，`Started` 后启动超时看护；
/// 超时前没有新的加载事件且窗口仍存在时，向 Core 上报页面加载失败故障。
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_page_load_event(
    app: &AppHandle,
    token: &Arc<AtomicU64>,
    event: PageLoadEvent,
    label: &str,
    workspace_id: &WorkspaceId,
    plugin_id: &PluginId,
    domain: &str,
    launch_id: u64,
    timeout_secs: u64,
) {
    let generation = token.fetch_add(1, Ordering::SeqCst) + 1;
    if event != PageLoadEvent::Started {
        return;
    }
    let app = app.clone();
    let label = label.to_string();
    let workspace_id = workspace_id.clone();
    let plugin_id = plugin_id.clone();
    let domain = domain.to_string();
    let token = Arc::clone(token);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(timeout_secs)).await;
        if token.load(Ordering::SeqCst) != generation {
            return;
        }
        if app.get_webview_window(&label).is_none() {
            return;
        }
        let seconds_text = timeout_secs.to_string();
        let detail = crate::i18n::text_with(
            current_language(&app),
            "fault.pageLoadTimeout",
            &[("seconds", seconds_text.as_str())],
        );
        report_page_load_fault(&app, workspace_id, plugin_id, domain, launch_id, detail).await;
    });
}

/// 上报页面加载失败故障：排队到 Core，触发 `dialog.html` 故障窗并写日志。
///
/// 只对仍停留在 loading 阶段的实例上报：页面已完成内部 ready 握手说明插件可用，
/// 个别慢资源拖住 load 事件不算加载失败。
pub(super) async fn report_page_load_fault(
    app: &AppHandle,
    workspace_id: cogx_core::contract::WorkspaceId,
    plugin_id: cogx_core::contract::PluginId,
    domain: String,
    launch_id: u64,
    detail: String,
) {
    let server = match app.try_state::<WindowContext>() {
        Some(context) => Arc::clone(&context.server),
        None => return,
    };
    let log_server = Arc::clone(&server);
    let check_domain = domain.clone();
    let result = server
        .core
        .call(move |core| {
            let still_loading = core.with_tokens(|tokens| {
                tokens.lookup_by_domain(&check_domain).is_some_and(|entry| {
                    entry.launch_id() == Some(launch_id)
                        && entry.state() == Some(InstanceState::Loading)
                })
            });
            if !still_loading {
                return;
            }
            core.report_fault(
                PluginFaultKind::PageLoadFailed,
                workspace_id,
                plugin_id,
                domain,
                detail.as_str(),
            );
        })
        .await;
    if let Err(error) = result {
        crate::state::log_core_call_failure(&log_server, "window.page_load_fault", &error);
    }
}

/// 收到插件故障后弹出故障窗；同一插件同类型故障已有挂起弹窗时不再重复创建。
///
/// Core 准备与窗口创建分两段异步执行，避免在主线程上阻塞等待 Core。
pub fn open_fault_dialog(app: &AppHandle, fault: PluginFault) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let kind_text = match fault.kind {
        PluginFaultKind::ReadyTimeout => "ready_timeout",
        PluginFaultKind::PageStateTimeout => "page_state_timeout",
        PluginFaultKind::PageLoadFailed => "page_load_failed",
    };
    let plugin_id = fault.plugin_id.as_str().to_string();
    let detail = fault.message.clone();
    let prepare_fault = fault.clone();
    let port = context.port;
    let core = context.server.core.clone();
    let server = Arc::clone(&context.server);
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let prepared = core
            .call(move |core| {
                if core.has_pending_fault(&prepare_fault) {
                    return None;
                }
                let fault_id = core.next_notification_id();
                let source_label =
                    core.plugin_source_label(&prepare_fault.workspace_id, &prepare_fault.plugin_id);
                core.remember_fault(fault_id.clone(), prepare_fault);
                Some((fault_id, source_label))
            })
            .await;
        let prepared = match prepared {
            Ok(value) => value,
            Err(error) => {
                crate::state::log_core_call_failure(&server, "window.fault.open", &error);
                None
            }
        };
        let Some((fault_id, source_label)) = prepared else {
            return;
        };
        let app_main = app_handle.clone();
        let _ = app_handle.run_on_main_thread(move || {
            if let Err(error) = dialog::ensure_fault_window(
                &app_main,
                port,
                &fault_id,
                kind_text,
                &plugin_id,
                &detail,
                &source_label,
            ) {
                let fault_id_owned = fault_id.clone();
                spawn_core_task(&app_main, "window.fault.open", move |core| {
                    core.forget_fault(&fault_id_owned);
                });
                log_failure(
                    &app_main,
                    "window.open_fault",
                    format!("failed to open fault dialog: {error}").as_str(),
                );
            }
        });
    });
}

// 窗口与托盘操作失败：终端保留同样文本，同时写 JSONL 日志供日志查询页定位。
pub(crate) fn log_failure(app: &AppHandle, event: &str, detail: &str) {
    log_event(app, "error", event, "FAILED", detail);
}

// 按指定级别写窗口与托盘事件日志；上下文缺失（仅测试环境）时只输出终端。
pub(crate) fn log_event(app: &AppHandle, level: &str, event: &str, result: &str, detail: &str) {
    eprintln!("[cogx] {detail}");
    if let Some(context) = app.try_state::<WindowContext>() {
        context
            .server
            .logger()
            .log_system(level, None, None, event, result, Some(detail));
    }
}

// 读取窗口上下文里的服务端口；上下文缺失时返回 0（仅测试环境）。
fn current_port(app: &AppHandle) -> u16 {
    match app.try_state::<WindowContext>() {
        Some(context) => context.port,
        None => 0,
    }
}

/// 读取当前界面语言；窗口上下文缺失或 Core 未提供语言时回退默认语言。
pub(crate) fn current_language(app: &AppHandle) -> cogx_core::contract::UiLanguage {
    match app.try_state::<WindowContext>() {
        Some(context) => context
            .server
            .core
            .call_blocking(|core| core.current_language())
            .ok()
            .flatten()
            .unwrap_or_default(),
        None => Default::default(),
    }
}

/// 按当前语言查共享字典文案，供窗口标题等 Rust 创建的文本使用。
pub(crate) fn label(app: &AppHandle, key: &str) -> String {
    crate::i18n::text(current_language(app), key)
}

/// 按当前语言刷新 Rust 创建的窗口标题（控制中心、程序坞与三个 dialog 浮窗）。
pub fn apply_language(app: &AppHandle) {
    let language = current_language(app);
    for (label, window) in app.webview_windows() {
        let key = if label == CONTROL_WINDOW_LABEL {
            "labels.control_window_title"
        } else if cogx_core::address::is_dock_label(&label) {
            "labels.dock_window_title"
        } else if cogx_core::address::is_notify_label(&label) {
            "labels.notify_window_title"
        } else if cogx_core::address::is_confirm_label(&label) {
            "labels.confirm_window_title"
        } else if cogx_core::address::is_fault_label(&label) {
            "labels.fault_window_title"
        } else {
            continue;
        };
        let _ = window.set_title(crate::i18n::text(language, key).as_str());
    }
}
