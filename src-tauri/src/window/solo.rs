//! Solo 插件窗口：创建、位置状态恢复与落盘、实时外观应用、居回与销毁清理。

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

use cogx_core::CogxError;
use cogx_core::MonitorRect;
use cogx_core::address::solo_url;
use cogx_core::address::solo_window_label;
use cogx_core::address::weblet_window_label;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginId;
use cogx_core::contract::PluginName;
use cogx_core::contract::SoloMeta;
use cogx_core::contract::SoloWindowState;
use cogx_core::contract::WebletMeta;
use cogx_core::contract::WorkspaceId;
use cogx_core::window_state::SoloSizeConstraints;
use cogx_core::window_state::load_solo_state;
use cogx_core::window_state::save_solo_state;
use tauri::AppHandle;
use tauri::LogicalPosition;
use tauri::LogicalSize;
use tauri::Manager;
use tauri::Monitor;
use tauri::Position;
use tauri::Size;
use tauri::WebviewUrl;
use tauri::WebviewWindow;
use tauri::WebviewWindowBuilder;
use tauri::WindowEvent;
use tauri::webview::PageLoadEvent;

use super::WindowContext;
use super::appearance;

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
    /// 是否为 Weblet 窗口（固定系统边框，忽略无边框设置）。
    pub is_weblet: bool,
    /// 插件 `meta.solo.transparent` 声明的默认透明背景标记。
    pub transparent_default: bool,
    /// 当前开发者工具开关是否打开。
    pub devtools_open: bool,
    /// 当前是否置顶。
    pub always_on_top: bool,
    /// 当前是否鼠标穿透。
    pub click_through: bool,
    /// 当前是否保留系统边框；Weblet 固定为 true。
    pub frame: bool,
    /// 当前背景不透明度（0–1）。
    pub opacity: f64,
    /// 当前背景颜色（`#RRGGBB`）。
    pub background_color: Option<String>,
    /// 当前是否显示（托盘显示/隐藏切换记录）。
    pub visible: bool,
}

// Solo 窗口打开所需参数集合。
pub(super) struct SoloOpenRequest {
    /// 工作区短 ID。
    pub(super) workspace_id: WorkspaceId,
    /// 插件标识，决定状态文件名。
    pub(super) plugin_id: PluginId,
    /// 插件名，用于生成窗口标签。
    pub(super) plugin_name: PluginName,
    /// 插件域，作为窗口 URL 主机名。
    pub(super) domain: String,
    /// 窗口标题。
    pub(super) title: String,
    /// 工作区根目录，用于读写 Solo 状态文件。
    pub(super) workspace_root: PathBuf,
    /// 首次启动的尺寸与外观预设。
    pub(super) solo: SoloMeta,
    /// Weblet 声明；为空表示普通 Solo 窗口。
    pub(super) weblet: Option<WebletMeta>,
}

// 创建或聚焦 Solo 独立窗口：恢复状态、出屏收回、置顶/穿透、外观样式与事件持久化。
pub(super) fn ensure_solo_window(
    app: &AppHandle,
    port: u16,
    request: SoloOpenRequest,
) -> anyhow::Result<()> {
    let is_weblet = request.weblet.is_some();
    let label = if is_weblet {
        weblet_window_label(&request.workspace_id, &request.plugin_name)
    } else {
        solo_window_label(&request.workspace_id, &request.plugin_name)
    };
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
    // Weblet 固定系统标题栏与边框，忽略无边框设置；透明背景仍可用。
    if is_weblet {
        state.frame = true;
    }
    state.sanitize();
    let fitted = state.fit_to_monitors(&constraints, &monitors);
    let transparent_default = request.solo.transparent;
    let appearance_css = appearance::build_css(
        state.opacity,
        state.background_color.as_deref(),
        transparent_default,
    );
    let appearance_init = appearance::initialization_script(&appearance_css);
    // 统一用透明窗口创建，保证之后拖动透明度滑块时桌面能透出来；默认白底由外观样式补齐。
    let window = if is_weblet {
        super::weblet::build_weblet_window(
            app,
            &label,
            port,
            &request,
            &state,
            &appearance_css,
            &constraints,
        )?
    } else {
        let url = solo_url(port, &request.domain)
            .parse::<tauri::Url>()
            .map_err(|error| anyhow::anyhow!("invalid solo window url: {error}"))?;
        WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
            .title(request.title.clone())
            .inner_size(state.width, state.height)
            .min_inner_size(constraints.min_width, constraints.min_height)
            .position(state.x, state.y)
            .decorations(state.frame)
            .transparent(true)
            .always_on_top(state.always_on_top)
            .browser_accelerator_keys(false)
            .disable_drag_drop_handler()
            .initialization_script(appearance_init)
            .on_page_load(page_load_hook(app, &request.domain))
            .build()?
    };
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
        is_weblet,
        transparent_default,
        devtools_open: false,
        always_on_top: state.always_on_top,
        click_through: state.click_through,
        frame: state.frame,
        opacity: state.opacity,
        background_color: state.background_color.clone(),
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

// 页面加载完成时按登记条目重新应用外观样式，覆盖重载后的初始值。
pub(super) fn page_load_hook(
    app: &AppHandle,
    domain: &str,
) -> impl Fn(WebviewWindow, tauri::webview::PageLoadPayload<'_>) + Send + Sync + 'static {
    let app_handle = app.clone();
    let domain_owned = domain.to_string();
    move |window, payload| {
        if matches!(payload.event(), PageLoadEvent::Finished) {
            reapply_appearance(&app_handle, &window, &domain_owned);
        }
    }
}

// 按当前登记的外观参数重新注入页面样式。
fn reapply_appearance(app: &AppHandle, window: &WebviewWindow, domain: &str) {
    let css = match app.try_state::<WindowContext>() {
        Some(context) => {
            let solos = match context.solos.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            match solos.get(domain) {
                Some(entry) => appearance_css_from_entry(entry),
                None => return,
            }
        }
        None => return,
    };
    let _ = window.eval(appearance::apply_script(&css));
}

// 由登记条目生成当前外观 CSS。
fn appearance_css_from_entry(entry: &SoloWindowEntry) -> String {
    appearance::build_css(
        entry.opacity,
        entry.background_color.as_deref(),
        entry.transparent_default,
    )
}

// 监听 Solo 窗口移动/缩放并节流落盘，关闭时最终保存并终止实例。
fn attach_solo_events(app: &AppHandle, window: &WebviewWindow, domain: &str) {
    let app_handle = app.clone();
    let domain_owned = domain.to_string();
    let window_label = window.label().to_string();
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
            crate::ipc::cleanup_weblet(&app_handle, &window_label);
            cleanup_solo_window(&app_handle, &domain_owned);
        }
        _ => {}
    });
}

// 关闭指定插件域的 Solo 窗口；窗口不存在时直接清理登记。
pub(crate) fn close_solo_window(app: &AppHandle, domain: &str) {
    let label = match app.try_state::<WindowContext>() {
        Some(context) => context.solo_label(domain),
        None => None,
    };
    let Some(label) = label else {
        return;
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
            .terminate_instance_if_in_window(domain, &entry.label);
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
        frame: entry.frame,
        opacity: entry.opacity,
        background_color: entry.background_color.clone(),
    })
}

/// 把持久化的外观实时应用到 Solo/Weblet 窗口，并同步窗口登记表。
///
/// 仅做尽力而为的窗口调用：窗口已销毁或平台不支持某项设置时只跳过，不影响已落盘状态。
pub(crate) fn apply_solo_appearance(app: &AppHandle, domain: &str, state: &SoloWindowState) {
    let snapshot = {
        let Some(context) = app.try_state::<WindowContext>() else {
            return;
        };
        let mut solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let Some(entry) = solos.get_mut(domain) else {
            return;
        };
        entry.always_on_top = state.always_on_top;
        entry.click_through = state.click_through;
        entry.frame = if entry.is_weblet { true } else { state.frame };
        entry.opacity = state.opacity;
        entry.background_color = state.background_color.clone();
        (
            entry.label.clone(),
            entry.is_weblet,
            entry.transparent_default,
        )
    };
    let (label, is_weblet, transparent_default) = snapshot;
    let Some(window) = app.get_webview_window(&label) else {
        return;
    };
    let _ = window.set_always_on_top(state.always_on_top);
    let _ = window.set_ignore_cursor_events(state.click_through);
    if !is_weblet {
        let _ = window.set_decorations(state.frame);
    }
    let css = appearance::build_css(
        state.opacity,
        state.background_color.as_deref(),
        transparent_default,
    );
    let _ = window.eval(appearance::apply_script(&css));
}

/// 读取 Solo/Weblet 窗口的实时状态（几何来自窗口，外观来自登记条目）。
pub(crate) fn live_solo_state(
    app_handle: Option<&AppHandle>,
    domain: &str,
) -> Option<SoloWindowState> {
    let app = app_handle?;
    let context = app.try_state::<WindowContext>()?;
    let entry = {
        let solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        solos.get(domain).cloned()?
    };
    let window = app.get_webview_window(&entry.label)?;
    window_state(&window, &entry)
}

/// 查询 Solo 窗口开发者工具开关登记；窗口层缺失或未登记返回 false。
pub(crate) fn is_solo_devtools_open(app_handle: Option<&AppHandle>, domain: &str) -> bool {
    let Some(app) = app_handle else {
        return false;
    };
    let Some(context) = app.try_state::<WindowContext>() else {
        return false;
    };
    let solos = match context.solos.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    match solos.get(domain) {
        Some(entry) => entry.devtools_open,
        None => false,
    }
}

/// 把 Solo/Weblet 窗口拉回主显示器中央，显示并聚焦窗口，随后写回位置状态。
pub(crate) fn center_solo_window(app: &AppHandle, domain: &str) -> anyhow::Result<SoloWindowState> {
    let Some(context) = app.try_state::<WindowContext>() else {
        return Err(CogxError::new(ErrorCode::NotSupported, "window layer is unavailable").into());
    };
    let entry = {
        let solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match solos.get(domain) {
            Some(value) => value.clone(),
            None => return Err(CogxError::not_found("solo window is not open").into()),
        }
    };
    let Some(window) = app.get_webview_window(&entry.label) else {
        return Err(CogxError::not_found("solo window is not open").into());
    };
    let monitor = primary_monitor_rect(app)
        .ok_or_else(|| CogxError::new(ErrorCode::NotSupported, "primary monitor is unavailable"))?;
    let mut state = match window_state(&window, &entry) {
        Some(value) => value,
        None => load_solo_state(&entry.workspace_root, &entry.plugin_id).unwrap_or_default(),
    };
    state.sanitize();
    state.center_on(&monitor);
    let position = Position::Logical(LogicalPosition::new(state.x, state.y));
    window
        .set_position(position)
        .map_err(|error| anyhow::anyhow!("failed to center solo window: {error}"))?;
    let size = Size::Logical(LogicalSize::new(state.width, state.height));
    let _ = window.set_size(size);
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
    save_solo_state(&entry.workspace_root, &entry.plugin_id, &state)?;
    Ok(state)
}

/// 控制 Solo/Weblet 窗口开发者工具开关，并同步窗口登记表里的开关状态。
pub(crate) fn set_solo_devtools(app: &AppHandle, domain: &str, open: bool) -> anyhow::Result<()> {
    let Some(context) = app.try_state::<WindowContext>() else {
        return Err(CogxError::new(ErrorCode::NotSupported, "window layer is unavailable").into());
    };
    let label = {
        let solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match solos.get(domain) {
            Some(entry) => entry.label.clone(),
            None => return Err(CogxError::not_found("solo window is not open").into()),
        }
    };
    let Some(window) = app.get_webview_window(&label) else {
        return Err(CogxError::not_found("solo window is not open").into());
    };
    #[cfg(debug_assertions)]
    {
        if open {
            window.open_devtools();
        } else {
            window.close_devtools();
        }
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = &window;
        if open {
            return Err(CogxError::new(
                ErrorCode::NotSupported,
                "devtools are unavailable in release builds",
            )
            .into());
        }
    }
    {
        let mut solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(entry) = solos.get_mut(domain) {
            entry.devtools_open = open;
        }
    }
    Ok(())
}

// 读取主显示器逻辑可用区域；无主显示器时回落到第一块可用显示器。
fn primary_monitor_rect(app: &AppHandle) -> Option<MonitorRect> {
    if let Ok(Some(monitor)) = app.primary_monitor() {
        return Some(monitor_to_rect(&monitor));
    }
    match app.available_monitors() {
        Ok(monitors) => monitors.first().map(monitor_to_rect),
        Err(_) => None,
    }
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
