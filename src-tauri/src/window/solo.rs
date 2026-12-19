//! Solo 插件窗口：创建、位置状态恢复与落盘、置顶/穿透、托盘联动与销毁清理。

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

use cogx_core::MonitorRect;
use cogx_core::address::solo_url;
use cogx_core::address::solo_window_label;
use cogx_core::address::weblet_window_label;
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
use tauri::Manager;
use tauri::Monitor;
use tauri::WebviewUrl;
use tauri::WebviewWindow;
use tauri::WebviewWindowBuilder;
use tauri::WindowEvent;

use super::WindowContext;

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

// 创建或聚焦 Solo 独立窗口：恢复状态、出屏收回、置顶/穿透与事件持久化。
pub(super) fn ensure_solo_window(
    app: &AppHandle,
    port: u16,
    request: SoloOpenRequest,
) -> anyhow::Result<()> {
    let label = if request.weblet.is_some() {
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
    if request.weblet.is_some() {
        state.frame = true;
    }
    state.sanitize();
    let fitted = state.fit_to_monitors(&constraints, &monitors);
    let transparent_window = request.solo.transparent || state.opacity < 1.0;
    let window = if request.weblet.is_some() {
        super::weblet::build_weblet_window(
            app,
            &label,
            port,
            &request,
            &state,
            transparent_window,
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
            .transparent(transparent_window)
            .always_on_top(state.always_on_top)
            .browser_accelerator_keys(false)
            .disable_drag_drop_handler()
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
