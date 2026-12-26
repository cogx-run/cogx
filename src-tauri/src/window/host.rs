//! 宿主窗口：控制中心与工作区主窗的创建、聚焦、关闭与销毁收尾。

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use cogx_core::MonitorRect;
use cogx_core::address::control_url;
use cogx_core::address::workspace_label;
use cogx_core::address::workspace_url;
use cogx_core::contract::MainWindowState;
use cogx_core::contract::WorkspaceId;
use cogx_core::identity::WindowKind;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindow;
use tauri::WebviewWindowBuilder;
use tauri::WindowEvent;

use super::CONTROL_WINDOW_LABEL;
use super::WindowContext;
use super::geometry::logical_monitor_rect;
use super::geometry::physical_to_logical;
use super::geometry::restore_main_window_state;
use cogx_core::lock_recover;

/// 工作区主窗移动/缩放后的落盘防抖间隔。
const WINDOW_STATE_SAVE_DEBOUNCE_MS: u64 = 300;

/// 创建或聚焦控制中心窗口；被托盘隐藏时重新显示并聚焦。
pub fn ensure_control_window(app: &AppHandle, port: u16) -> anyhow::Result<()> {
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.core.call_blocking(|core| {
            core.ensure_host_window_token(CONTROL_WINDOW_LABEL, WindowKind::Control, None, None)
        })??;
    }
    if let Some(window) = app.get_webview_window(CONTROL_WINDOW_LABEL) {
        crate::window::focus_window(&window);
        return Ok(());
    }
    let control_title = super::label(app, "labels.control_window_title");
    let window = match build_host_window(
        app,
        CONTROL_WINDOW_LABEL,
        &control_url(port),
        &control_title,
        1000.0,
        700.0,
        None,
    ) {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌。
            if let Some(context) = app.try_state::<WindowContext>()
                && let Err(cleanup_error) = context
                    .server
                    .core
                    .call_blocking(|core| core.revoke_host_window(CONTROL_WINDOW_LABEL))
            {
                crate::state::log_core_call_failure(
                    &context.server,
                    "window.control.create",
                    &cleanup_error,
                );
            }
            return Err(error);
        }
    };
    attach_control_window_events(app, &window);
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.logger().log_system(
            "info",
            None,
            None,
            "window.host",
            "OPENED",
            Some(CONTROL_WINDOW_LABEL),
        );
    }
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
            if let Err(error) = context
                .server
                .core
                .call_blocking(|core| core.revoke_host_window(CONTROL_WINDOW_LABEL))
            {
                crate::state::log_core_call_failure(
                    &context.server,
                    "window.control.close",
                    &error,
                );
            }
            context.server.logger().log_system(
                "info",
                None,
                None,
                "window.host",
                "CLOSED",
                Some(CONTROL_WINDOW_LABEL),
            );
        }
    });
}

/// 创建或聚焦工作区主窗；同短 ID 只保留一个主窗。
pub fn ensure_workspace_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
    name: &str,
) -> anyhow::Result<()> {
    let label = workspace_label(workspace_id);
    if let Some(context) = app.try_state::<WindowContext>() {
        let label_owned = label.clone();
        let workspace_owned = workspace_id.clone();
        context.server.core.call_blocking(move |core| {
            core.ensure_host_window_token(
                &label_owned,
                WindowKind::Workspace,
                Some(workspace_owned),
                None,
            )
        })??;
    }
    if let Some(window) = app.get_webview_window(&label) {
        crate::window::focus_window(&window);
        return Ok(());
    }
    let title = format!("CogX · {name} ({})", workspace_id.as_str());
    let monitors = available_monitor_rects(app);
    let restored = app
        .try_state::<WindowContext>()
        .and_then(|context| {
            let workspace_owned = workspace_id.clone();
            context
                .server
                .core
                .call_blocking(move |core| core.workspace_main_window_state(&workspace_owned))
                .unwrap_or(None)
        })
        .and_then(|state| restore_main_window_state(&state, &monitors));
    let placement_for_track = restored;
    let window = match build_host_window(
        app,
        &label,
        &workspace_url(port, workspace_id),
        &title,
        1120.0,
        760.0,
        restored,
    ) {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时回收刚签发的令牌，避免工作区被误判为仍有存活窗口。
            if let Some(context) = app.try_state::<WindowContext>() {
                let label_owned = label.clone();
                if let Err(cleanup_error) = context
                    .server
                    .core
                    .call_blocking(move |core| core.revoke_host_window(&label_owned))
                {
                    crate::state::log_core_call_failure(
                        &context.server,
                        "window.workspace.create",
                        &cleanup_error,
                    );
                }
            }
            return Err(error);
        }
    };
    attach_workspace_window_events(app, &window, workspace_id, &label, placement_for_track);
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.logger().log_system(
            "info",
            Some(workspace_id),
            None,
            "window.host",
            "OPENED",
            Some(label.as_str()),
        );
    }
    Ok(())
}

// 读取当前所有显示器的逻辑可用区域，供主窗恢复前校验越界。
fn available_monitor_rects(app: &AppHandle) -> Vec<MonitorRect> {
    let mut rects: Vec<MonitorRect> = Vec::new();
    let Ok(monitors) = app.available_monitors() else {
        return rects;
    };
    for monitor in monitors {
        let position = monitor.position();
        let size = monitor.size();
        if let Some(rect) = logical_monitor_rect(
            (position.x, position.y),
            (size.width, size.height),
            monitor.scale_factor(),
        ) {
            rects.push(rect);
        }
    }
    rects
}

// 主窗几何跟踪状态：保存最近一次普通形态几何与最大化标记，并用代际编号做防抖。
#[derive(Default)]
struct WindowPlacementTrack {
    normal: Option<(f64, f64, f64, f64)>,
    maximized: bool,
    generation: u64,
}

// 工作区主窗事件：移动/缩放防抖保存；关闭与销毁时立即落盘，销毁时再做令牌与实例收尾。
fn attach_workspace_window_events(
    app: &AppHandle,
    window: &WebviewWindow,
    workspace_id: &WorkspaceId,
    label: &str,
    restored: Option<MainWindowState>,
) {
    let initial_normal = match restored.as_ref() {
        Some(state) => Some((state.x, state.y, state.w, state.h)),
        None => read_window_rect(window),
    };
    let initial_maximized = restored
        .as_ref()
        .map(|state| state.maximized)
        .unwrap_or_else(|| window.is_maximized().unwrap_or(false));
    let track = Arc::new(Mutex::new(WindowPlacementTrack {
        normal: initial_normal,
        maximized: initial_maximized,
        generation: 0,
    }));
    let app_handle = app.clone();
    let workspace_owned = workspace_id.clone();
    let label_owned = label.to_string();
    let window_owned = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_)
        | WindowEvent::Resized(_)
        | WindowEvent::ScaleFactorChanged { .. } => {
            schedule_workspace_window_save(&app_handle, &workspace_owned, &window_owned, &track);
        }
        WindowEvent::CloseRequested { .. } => {
            flush_workspace_window_save(&app_handle, &workspace_owned, &label_owned, &track);
        }
        WindowEvent::Destroyed => {
            flush_workspace_window_save(&app_handle, &workspace_owned, &label_owned, &track);
            handle_workspace_window_destroyed(&app_handle, &workspace_owned, &label_owned);
        }
        _ => {}
    });
}

// 读取窗口当前逻辑几何；查看失败时返回 None。
fn read_window_rect(window: &WebviewWindow) -> Option<(f64, f64, f64, f64)> {
    let position = window.outer_position().ok()?;
    let size = window.inner_size().ok()?;
    let scale_factor = window.scale_factor().ok()?;
    physical_to_logical(
        (position.x, position.y),
        (size.width, size.height),
        scale_factor,
    )
}

// 更新普通几何与最大化状态，并安排 300ms 防抖保存；新事件到来时旧任务自动失效。
fn schedule_workspace_window_save(
    app: &AppHandle,
    workspace_id: &WorkspaceId,
    window: &WebviewWindow,
    track: &Arc<Mutex<WindowPlacementTrack>>,
) {
    let state = {
        let mut guard = lock_recover(track);
        let maximized = window.is_maximized().unwrap_or(false);
        if !maximized && let Some(rect) = read_window_rect(window) {
            guard.normal = Some(rect);
        }
        guard.maximized = maximized;
        let Some(normal) = guard.normal else {
            return;
        };
        guard.generation = guard.generation.wrapping_add(1);
        (
            MainWindowState {
                x: normal.0,
                y: normal.1,
                w: normal.2,
                h: normal.3,
                maximized: guard.maximized,
            },
            guard.generation,
        )
    };
    let app_handle = app.clone();
    let workspace_owned = workspace_id.clone();
    let track_owned = Arc::clone(track);
    let (state, generation) = state;
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(WINDOW_STATE_SAVE_DEBOUNCE_MS)).await;
        let still_current = {
            let guard = lock_recover(&track_owned);
            guard.generation == generation
        };
        if !still_current {
            return;
        }
        save_workspace_window_state(&app_handle, &workspace_owned, state);
    });
}

// 立即保存最后状态并让未执行的防抖任务失效；关闭或销毁窗口时调用。
fn flush_workspace_window_save(
    app: &AppHandle,
    workspace_id: &WorkspaceId,
    label: &str,
    track: &Arc<Mutex<WindowPlacementTrack>>,
) {
    let state = {
        let mut guard = lock_recover(track);
        guard.generation = guard.generation.wrapping_add(1);
        if let Some(window) = app.get_webview_window(label) {
            let maximized = window.is_maximized().unwrap_or(guard.maximized);
            if !maximized && let Some(rect) = read_window_rect(&window) {
                guard.normal = Some(rect);
            }
            guard.maximized = maximized;
        }
        let Some(normal) = guard.normal else {
            return;
        };
        MainWindowState {
            x: normal.0,
            y: normal.1,
            w: normal.2,
            h: normal.3,
            maximized: guard.maximized,
        }
    };
    save_workspace_window_state(app, workspace_id, state);
}

// 写入 workspace.json 的 main_window；失败只记系统日志，不阻断窗口关闭。
fn save_workspace_window_state(
    app: &AppHandle,
    workspace_id: &WorkspaceId,
    state: MainWindowState,
) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let workspace_owned = workspace_id.clone();
    let saved = context
        .server
        .core
        .call_blocking(move |core| core.save_workspace_main_window_state(&workspace_owned, state));
    let error = match saved {
        Ok(Ok(())) => return,
        Ok(Err(error)) => error,
        Err(error) => error,
    };
    context.server.logger().log_system(
        "warn",
        Some(workspace_id),
        None,
        "workspace.window",
        "SAVE_FAILED",
        Some(error.to_string().as_str()),
    );
}

// 工作区主窗关闭后的收尾：吊销令牌、终止该窗口承载的 Dock 实例；无剩余窗口与实例时自动卸载工作区。
fn handle_workspace_window_destroyed(app: &AppHandle, workspace_id: &WorkspaceId, label: &str) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let server = Arc::clone(&context.server);
    let label_owned = label.to_string();
    let workspace_owned = workspace_id.clone();
    if let Err(error) = server.core.call_blocking(move |core| {
        core.revoke_host_window(&label_owned);
        let terminated = core.terminate_instances_in_window(&workspace_owned, &label_owned);
        core.unload_workspace_if_idle(&workspace_owned);
        if terminated > 0 {
            core.notify_plugins_changed(&workspace_owned);
        }
    }) {
        crate::state::log_core_call_failure(&server, "window.workspace.close", &error);
    }
    context.server.logger().log_system(
        "info",
        Some(workspace_id),
        None,
        "window.host",
        "CLOSED",
        Some(label),
    );
    crate::tray::refresh_menu(app);
    // 退出偏好为“关掉最后一个窗口后彻底退出”时，最后一个窗口销毁后直接退出应用。
    let exit_mode = context
        .server
        .core
        .call_blocking(|core| core.settings().get().exit_mode)
        .unwrap_or(cogx_core::contract::ExitMode::KeepInTray);
    if exit_mode == cogx_core::contract::ExitMode::QuitOnLastWindow {
        let has_other_window = app
            .webview_windows()
            .keys()
            .any(|window_label| window_label != label);
        if !has_other_window {
            app.exit(0);
        }
    }
}

/// 关闭工作区主窗；主窗关闭不等于结束工作区，实例仍由服务端状态托管。
pub fn close_workspace_window(app: &AppHandle, workspace_id: &WorkspaceId) {
    let label = workspace_label(workspace_id);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.close();
    }
}

// 统一宿主窗口配置：外链到本地服务；有恢复状态时按逻辑坐标还原尺寸位置并最大化。
fn build_host_window(
    app: &AppHandle,
    label: &str,
    url: &str,
    title: &str,
    width: f64,
    height: f64,
    placement: Option<MainWindowState>,
) -> anyhow::Result<WebviewWindow> {
    let parsed = url
        .parse::<tauri::Url>()
        .map_err(|error| anyhow::anyhow!("invalid window url {url}: {error}"))?;
    let chrome = crate::platform::window::host_window_chrome();
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::External(parsed))
        .title(title)
        .decorations(chrome.decorations)
        .transparent(chrome.transparent)
        .background_color(chrome.background)
        .browser_accelerator_keys(false)
        .zoom_hotkeys_enabled(false)
        .disable_drag_drop_handler()
        .browser_accelerator_keys(false)
        // 关闭 Tauri 系统拖放接管，页面内原生 HTML5 拖放（导入 zip/文件夹）才能在所有平台生效。
        .disable_drag_drop_handler();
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
    match &placement {
        Some(state) => {
            builder = builder
                .inner_size(state.w, state.h)
                .position(state.x, state.y);
        }
        None => {
            builder = builder.inner_size(width, height);
        }
    }
    let window = builder.build()?;
    crate::platform::window::apply_host_window_corners(&window);
    if let Some(state) = placement
        && state.maximized
    {
        let _ = window.maximize();
    }
    let _ = window.set_focus();
    Ok(window)
}
