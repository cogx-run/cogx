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
use tauri::WebviewWindow;
use tauri::WindowEvent;

use super::CONTROL_WINDOW_LABEL;
use super::WindowContext;
use super::geometry::logical_monitor_rect;
use super::geometry::physical_to_logical;
use super::geometry::restore_main_window_state;
use cogx_core::lock_recover;

/// 工作区主窗移动/缩放后的落盘防抖间隔。
const WINDOW_STATE_SAVE_DEBOUNCE_MS: u64 = 300;

/// 控制中心与工作区主窗的最小逻辑尺寸（宽 × 高）。
const HOST_WINDOW_MIN_WIDTH: f64 = 360.0;
const HOST_WINDOW_MIN_HEIGHT: f64 = 280.0;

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
    let window = match super::build_host_window(
        app,
        super::HostWindowOptions {
            label: CONTROL_WINDOW_LABEL.to_string(),
            url: control_url(port),
            title: control_title,
            width: 1000.0,
            height: 700.0,
            min_size: Some((HOST_WINDOW_MIN_WIDTH, HOST_WINDOW_MIN_HEIGHT)),
            placement: None,
        },
    ) {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时异步回收刚签发的令牌。
            super::spawn_core_task(app, "window.control.create", |core| {
                core.revoke_host_window(CONTROL_WINDOW_LABEL);
            });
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
            // 控制中心关闭后主题上下文回到全局，避免下次从托盘打开时沿用上次工作区主题。
            {
                let mut guard = lock_recover(&context.server.control_theme_context);
                guard.update("global".to_string(), None);
            }
            super::spawn_core_task(&app_handle, "window.control.close", |core| {
                core.revoke_host_window(CONTROL_WINDOW_LABEL);
            });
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
        .and_then(|state| restore_main_window_state(&state, &monitors))
        .map(|mut state| {
            // 旧版保存的主窗状态可能小于当前最小尺寸，恢复时抬升到最小值。
            state.w = state.w.max(HOST_WINDOW_MIN_WIDTH);
            state.h = state.h.max(HOST_WINDOW_MIN_HEIGHT);
            state
        });
    let placement_for_track = restored;
    let window = match super::build_host_window(
        app,
        super::HostWindowOptions {
            label: label.clone(),
            url: workspace_url(port, workspace_id),
            title,
            width: 1120.0,
            height: 760.0,
            min_size: Some((HOST_WINDOW_MIN_WIDTH, HOST_WINDOW_MIN_HEIGHT)),
            placement: restored,
        },
    ) {
        Ok(value) => value,
        Err(error) => {
            // 窗口创建失败时异步回收刚签发的令牌，避免工作区被误判为仍有存活窗口。
            let label_owned = label.clone();
            super::spawn_core_task(app, "window.workspace.create", move |core| {
                core.revoke_host_window(&label_owned);
            });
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
            if let Some(state) = take_flush_state(&app_handle, &label_owned, &track) {
                let app_for_save = app_handle.clone();
                let workspace_for_save = workspace_owned.clone();
                tauri::async_runtime::spawn(async move {
                    save_workspace_window_state(&app_for_save, &workspace_for_save, state).await;
                });
            }
        }
        WindowEvent::Destroyed => {
            let final_state = take_flush_state(&app_handle, &label_owned, &track);
            handle_workspace_window_destroyed(
                &app_handle,
                &workspace_owned,
                &label_owned,
                final_state,
            );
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
        save_workspace_window_state(&app_handle, &workspace_owned, state).await;
    });
}

// 读取最后状态并让未执行的防抖任务失效；关闭或销毁窗口时调用。
fn take_flush_state(
    app: &AppHandle,
    label: &str,
    track: &Arc<Mutex<WindowPlacementTrack>>,
) -> Option<MainWindowState> {
    let mut guard = lock_recover(track);
    guard.generation = guard.generation.wrapping_add(1);
    if let Some(window) = app.get_webview_window(label) {
        let maximized = window.is_maximized().unwrap_or(guard.maximized);
        if !maximized && let Some(rect) = read_window_rect(&window) {
            guard.normal = Some(rect);
        }
        guard.maximized = maximized;
    }
    let normal = guard.normal?;
    Some(MainWindowState {
        x: normal.0,
        y: normal.1,
        w: normal.2,
        h: normal.3,
        maximized: guard.maximized,
    })
}

// 写入 workspace.json 的 main_window；失败只记系统日志，不阻断窗口关闭。
async fn save_workspace_window_state(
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
        .call(move |core| core.save_workspace_main_window_state(&workspace_owned, state))
        .await;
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

// 工作区主窗关闭后的收尾：先落盘窗口状态，再吊销令牌、终止 Dock 实例并按需退出应用。
fn handle_workspace_window_destroyed(
    app: &AppHandle,
    workspace_id: &WorkspaceId,
    label: &str,
    final_state: Option<MainWindowState>,
) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let server = Arc::clone(&context.server);
    let core = context.server.core.clone();
    let label_owned = label.to_string();
    let workspace_owned = workspace_id.clone();
    let workspace_log = workspace_id.clone();
    let label_log = label.to_string();
    let app_handle = app.clone();
    let log_server = Arc::clone(&server);
    tauri::async_runtime::spawn(async move {
        let outcome = core
            .call(move |core| {
                if let Some(state) = final_state
                    && let Err(error) =
                        core.save_workspace_main_window_state(&workspace_owned, state)
                {
                    core.logger().log_system(
                        "warn",
                        Some(&workspace_owned),
                        None,
                        "workspace.window",
                        "SAVE_FAILED",
                        Some(error.to_string().as_str()),
                    );
                }
                let terminated = core.terminate_instances_in_window(&workspace_owned, &label_owned);
                if terminated > 0 {
                    core.notify_plugins_changed(&workspace_owned);
                }
                core.revoke_host_window(&label_owned);
                core.unload_workspace_if_idle(&workspace_owned);
                core.settings().get().exit_mode
            })
            .await;
        let exit_mode = match outcome {
            Ok(value) => value,
            Err(error) => {
                crate::state::log_core_call_failure(&log_server, "window.workspace.close", &error);
                cogx_core::contract::ExitMode::KeepInTray
            }
        };
        log_server.logger().log_system(
            "info",
            Some(&workspace_log),
            None,
            "window.host",
            "CLOSED",
            Some(label_log.as_str()),
        );
        let app_for_main = app_handle.clone();
        let label_for_exit = label_log.clone();
        let _ = app_handle.run_on_main_thread(move || {
            crate::tray::refresh_menu(&app_for_main);
            // 退出偏好为“关掉最后一个窗口后彻底退出”时，最后一个窗口销毁后直接退出应用。
            if exit_mode == cogx_core::contract::ExitMode::QuitOnLastWindow {
                let has_other_window = app_for_main
                    .webview_windows()
                    .keys()
                    .any(|window_label| window_label != &label_for_exit);
                if !has_other_window {
                    app_for_main.exit(0);
                }
            }
        });
    });
}

/// 关闭工作区主窗；主窗关闭不等于结束工作区，实例仍由服务端状态托管。
pub fn close_workspace_window(app: &AppHandle, workspace_id: &WorkspaceId) {
    let label = workspace_label(workspace_id);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.close();
    }
}

// 主窗几何与最大化状态由 host 模块单独维护，构建逻辑见 `super::build_host_window`。
