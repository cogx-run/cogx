//! Solo 插件窗口：创建、位置状态恢复与落盘、实时外观应用、居回与销毁清理。

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;

use cogx_core::CogxError;
use cogx_core::MonitorRect;
use cogx_core::address::solo_url;
use cogx_core::address::solo_window_label;
use cogx_core::address::weblet_window_label;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::PluginId;
use cogx_core::contract::SoloMeta;
use cogx_core::contract::SoloWindowState;
use cogx_core::contract::WebletMeta;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::SoloWindowRuntime;
use cogx_core::window_state::SoloSizeConstraints;
use cogx_core::window_state::load_solo_state;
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

use super::WindowContext;

/// Solo 窗口打开所需参数集合。
#[derive(Clone)]
pub(crate) struct SoloOpenRequest {
    /// 工作区短 ID。
    pub(super) workspace_id: WorkspaceId,
    /// 插件标识，决定状态文件名并生成窗口标签。
    pub(super) plugin_id: PluginId,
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
    /// 实例启动代际，用于窗口复用判断、销毁清理与页面加载故障看护。
    pub(super) launch_id: u64,
}

/// 创建或聚焦 Solo 独立窗口：恢复状态、出屏收回、置顶/穿透、外观样式与事件持久化。
pub(super) fn ensure_solo_window(
    app: &AppHandle,
    port: u16,
    request: SoloOpenRequest,
) -> anyhow::Result<()> {
    let is_weblet = request.weblet.is_some();
    let label = if is_weblet {
        weblet_window_label(&request.workspace_id, &request.plugin_id)
    } else {
        solo_window_label(&request.workspace_id, &request.plugin_id)
    };
    if let Some(window) = app.get_webview_window(&label) {
        let context = app.state::<WindowContext>();
        let same_launch = context
            .solo_windows()
            .get(&request.domain)
            .map(|cached| cached.runtime.launch_id == request.launch_id)
            .unwrap_or(false);
        if !same_launch {
            // 旧窗口仍处于销毁流程：登记待补建请求，等 Destroyed 收尾后重建。
            context.set_pending_solo_open(&label, port, request);
            let _ = window.close();
            return Ok(());
        }
        crate::window::focus_window(&window);
        if let Some(cached) = context.solo_windows().get(&request.domain) {
            let mut runtime = cached.runtime.clone();
            runtime.visible = true;
            context.solo_windows().update_runtime(&runtime);
            if let Some(state) = state::window_state(&window, &runtime) {
                context
                    .solo_windows()
                    .update_state(&request.domain, state, false);
            }
        }
        let domain_owned = request.domain.clone();
        crate::window::spawn_core_task(app, "solo.window.show", move |core| {
            core.update_solo_window(&domain_owned, |entry| entry.visible = true);
        });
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
    state.sanitize();
    // 一般 Solo 插件可启用透明背景；Weblet 强制系统标题栏、不透明且不参与鼠标穿透。
    let transparent_capable = !is_weblet;
    if is_weblet {
        state.titlebar = true;
        state.click_through = false;
        state.transparent = false;
    }
    let fitted = state.fit_to_monitors(&constraints, &monitors);
    // 任意 Solo 窗口（含 Weblet）都保留透明窗口能力，运行时切换透明背景时只需改 Webview 背景色。
    let window = if is_weblet {
        super::weblet::build_weblet_window(app, &label, port, &request, &state, &constraints)?
    } else {
        let url = solo_url(port, &request.domain)
            .parse::<tauri::Url>()
            .map_err(|error| anyhow::anyhow!("invalid solo window url: {error}"))?;
        let load_token = Arc::new(AtomicU64::new(0));
        let event_token = Arc::clone(&load_token);
        let watchdog_app = app.clone();
        let watchdog_workspace = request.workspace_id.clone();
        let watchdog_plugin = request.plugin_id.clone();
        let watchdog_domain = request.domain.clone();
        let watchdog_label = label.clone();
        let watchdog_launch_id = request.launch_id;
        let chrome =
            crate::platform::window::plugin_window_chrome(state.titlebar, transparent_capable);
        let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
            .title(request.title.clone())
            .inner_size(state.width, state.height)
            .min_inner_size(constraints.min_width, constraints.min_height)
            .resizable(request.solo.resizable)
            .position(state.x, state.y)
            .decorations(chrome.decorations)
            .transparent(chrome.transparent)
            .background_color(super::appearance::background_color(state.transparent))
            .browser_accelerator_keys(false)
            .zoom_hotkeys_enabled(false)
            .disable_drag_drop_handler()
            .always_on_top(state.always_on_top)
            .skip_taskbar(!state.show_in_taskbar)
            .on_page_load(move |_window, payload| {
                super::handle_page_load_event(
                    &watchdog_app,
                    &event_token,
                    payload.event(),
                    &watchdog_label,
                    &watchdog_workspace,
                    &watchdog_plugin,
                    &watchdog_domain,
                    watchdog_launch_id,
                    cogx_core::contract::PAGE_LOAD_TIMEOUT_SOLO_SECS,
                );
            });
        if chrome.transparent {
            builder = builder.no_redirection_bitmap(true);
        }
        if let Some(shadow) = chrome.shadow {
            builder = builder.shadow(shadow);
        }
        builder.build()?
    };
    // Weblet 不参与鼠标穿透，数据字段保持同构但逻辑中锁死为不启用。
    let click_through = if is_weblet {
        false
    } else {
        state.click_through
    };
    if click_through {
        let _ = window.set_ignore_cursor_events(true);
    }
    let entry = SoloWindowRuntime {
        domain: request.domain.clone(),
        label: label.clone(),
        workspace_id: request.workspace_id.clone(),
        plugin_id: request.plugin_id.clone(),
        workspace_root: request.workspace_root.clone(),
        title: request.title.clone(),
        is_weblet,
        titlebar: state.titlebar,
        transparent: state.transparent,
        devtools_open: false,
        always_on_top: state.always_on_top,
        click_through,
        show_in_taskbar: state.show_in_taskbar,
        visible: true,
        launch_id: request.launch_id,
    };
    {
        let context = app.state::<WindowContext>();
        context.solo_windows().insert(entry.clone(), state.clone());
        let domain = request.domain.clone();
        if let Err(error) = context
            .server
            .core
            .call_blocking(move |core| core.set_solo_window(&domain, entry))
        {
            crate::state::log_core_call_failure(&context.server, "solo.window.create", &error);
        }
    }
    // 首次创建或被收回屏内时立即写回规整后的状态。
    if !had_saved_state || fitted {
        save_entry_state(app, &request.domain);
    }
    attach_solo_events(app, &window, &request.domain, request.launch_id);
    let _ = window.set_focus();
    Ok(())
}

// 监听 Solo 窗口移动/缩放并防抖落盘，关闭时最终保存并终止实例。
fn attach_solo_events(app: &AppHandle, window: &WebviewWindow, domain: &str, launch_id: u64) {
    let app_handle = app.clone();
    let domain_owned = domain.to_string();
    let window_label = window.label().to_string();
    let save_generation = Arc::new(AtomicU64::new(0));
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            // 高频几何变化先写内存缓存，再防抖落盘，避免拖动时频繁写文件。
            let _ = state::refresh_cached_state(&app_handle, &domain_owned);
            let generation = save_generation.fetch_add(1, Ordering::SeqCst) + 1;
            schedule_solo_state_save(&app_handle, &domain_owned, &save_generation, generation);
        }
        WindowEvent::CloseRequested { .. } => {
            save_entry_state(&app_handle, &domain_owned);
        }
        WindowEvent::Destroyed => {
            save_entry_state(&app_handle, &domain_owned);
            crate::ipc::cleanup_weblet(&app_handle, &window_label);
            cleanup_solo_window(&app_handle, &domain_owned, &window_label, Some(launch_id));
        }
        _ => {}
    });
}

// 防抖落盘：静默 300ms 后把最新缓存状态交给阻塞线程写入磁盘。
fn schedule_solo_state_save(
    app: &AppHandle,
    domain: &str,
    generation_counter: &Arc<AtomicU64>,
    generation: u64,
) {
    let app_clone = app.clone();
    let domain_clone = domain.to_string();
    let counter = Arc::clone(generation_counter);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(state::SOLO_STATE_SAVE_DEBOUNCE_MS)).await;
        if counter.load(Ordering::SeqCst) != generation {
            return;
        }
        let Some(context) = app_clone.try_state::<WindowContext>() else {
            return;
        };
        let Some(cached) = context.solo_windows().get(&domain_clone) else {
            return;
        };
        if !cached.dirty {
            return;
        }
        let app_for_write = app_clone.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            state::persist_cached_blocking(&app_for_write, &cached);
        })
        .await;
    });
}

/// 关闭指定插件域的 Solo/Weblet 窗口；窗口不存在时按插件域清理登记。
///
/// 实例结束时令牌条目已移除，窗口标签由 Core 在结束前取出后随请求传入。
pub(crate) fn close_solo_window(app: &AppHandle, domain: &str, window_label: &str) {
    if let Some(window) = app.get_webview_window(window_label) {
        let _ = window.close();
    } else {
        cleanup_solo_window(app, domain, window_label, None);
    }
}

// 窗口销毁后的收尾：先落盘缓存状态，再异步终止运行实例并通知宿主前端刷新。
fn cleanup_solo_window(app: &AppHandle, domain: &str, window_label: &str, launch_id: Option<u64>) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    if let Some(cached) = context.solo_windows().get(domain)
        && cached.dirty
    {
        state::persist_cached_blocking(app, &cached);
    }
    let removed = context.solo_windows().remove(domain);
    if let Some(entry) = &removed {
        context.server.logger().log_system(
            "info",
            Some(&entry.runtime.workspace_id),
            Some(&entry.runtime.plugin_id),
            "window.solo",
            "CLOSED",
            Some(entry.runtime.domain.as_str()),
        );
    }
    let domain_owned = domain.to_string();
    let cached_workspace = removed
        .as_ref()
        .map(|entry| entry.runtime.workspace_id.clone());
    if let Some(launch_id) = launch_id {
        crate::window::spawn_core_task(app, "solo.window.close", move |core| {
            let workspace_id = cached_workspace.or_else(|| {
                core.solo_window(&domain_owned)
                    .map(|entry| entry.workspace_id)
            });
            let terminated = core.terminate_instance_if_launch(&domain_owned, launch_id);
            if let Some(workspace_id) = workspace_id {
                if terminated {
                    core.notify_plugins_changed(&workspace_id);
                }
                core.unload_workspace_if_idle(&workspace_id);
            }
        });
    }
    // 若有等待旧窗口销毁后补建的 Solo 请求，现在窗口已销毁，立即重建。
    let pending = context.take_pending_solo_open(window_label);
    if let Some((port, request)) = pending
        && let Err(error) = ensure_solo_window(app, port, request)
    {
        super::log_failure(
            app,
            "window.solo.reopen",
            format!("failed to reopen solo window: {error}").as_str(),
        );
    }
}

mod cache;
mod state;

pub(crate) use self::cache::SoloWindowCache;
pub(crate) use self::state::apply_solo_appearance;
pub(crate) use self::state::persist_solo_state;
pub(crate) use self::state::save_entry_state;
use self::state::window_state;

/// 把 Solo/Weblet 窗口拉回主显示器中央，显示并聚焦窗口，随后写回位置状态。
///
/// 窗口登记由 Core 直接传入，窗口层不回调 Core，避免在 Core 线程上重入。
pub(crate) fn center_solo_window(
    app: &AppHandle,
    entry: &SoloWindowRuntime,
) -> anyhow::Result<SoloWindowState> {
    let Some(window) = app.get_webview_window(&entry.label) else {
        return Err(CogxError::not_found("solo window is not open").into());
    };
    let monitor = primary_monitor_rect(app)
        .ok_or_else(|| CogxError::new(ErrorCode::NotSupported, "primary monitor is unavailable"))?;
    let mut state = match window_state(&window, entry) {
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
    crate::window::focus_window(&window);
    if let Some(context) = app.try_state::<WindowContext>() {
        context
            .solo_windows()
            .update_state(&entry.domain, state.clone(), true);
    }
    if !state::persist_state(app, entry, &state) {
        return Err(anyhow::anyhow!("failed to save solo window state"));
    }
    Ok(state)
}

/// 控制 Solo/Weblet 窗口开发者工具开关；登记状态由 Core 同步更新。
pub(crate) fn set_solo_devtools(
    app: &AppHandle,
    entry: &SoloWindowRuntime,
    open: bool,
) -> anyhow::Result<()> {
    let Some(window) = app.get_webview_window(&entry.label) else {
        return Err(CogxError::not_found("solo window is not open").into());
    };
    if open {
        window.open_devtools();
    } else {
        window.close_devtools();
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
