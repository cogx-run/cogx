//! 独立 Dock 窗口：毛玻璃自绘标题栏、自由缩放、位置尺寸记忆与销毁后恢复主窗内嵌形态。

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use cogx_core::address::dock_window_label;
use cogx_core::address::dock_window_url;
use cogx_core::contract::DockConfig;
use cogx_core::contract::MainWindowState;
use cogx_core::contract::WorkspaceId;
use cogx_core::lock_recover;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewWindow;
use tauri::WindowEvent;

use super::WindowContext;
use super::geometry::physical_to_logical;
use super::geometry::restore_main_window_state;

/// Dock 窗口默认宽度（逻辑像素）。
const DOCK_WINDOW_DEFAULT_WIDTH: f64 = 420.0;
/// Dock 窗口默认高度（逻辑像素）。
const DOCK_WINDOW_DEFAULT_HEIGHT: f64 = 420.0;
/// Dock 窗口最小宽度（逻辑像素）；与其它独立窗口保持一致，且大于卡片最小宽度避免横向滚动。
const DOCK_WINDOW_MIN_WIDTH: f64 = super::STANDALONE_WINDOW_MIN_WIDTH;
/// Dock 窗口最小高度（逻辑像素）。
const DOCK_WINDOW_MIN_HEIGHT: f64 = 160.0;
/// 位置尺寸落盘防抖间隔（毫秒）。
const DOCK_STATE_SAVE_DEBOUNCE_MS: u64 = 300;

/// Dock 窗口几何跟踪：普通形态最近矩形、复用的 MainWindowState 与防抖代际。
#[derive(Default)]
struct DockPlacementTrack {
    rect: Option<(f64, f64, f64, f64)>,
    generation: u64,
}

/// 创建或聚焦独立插件坞窗口；销毁时保存尺寸并恢复主窗内嵌形态。
pub(super) fn ensure_dock_window(
    app: &AppHandle,
    port: u16,
    workspace_id: &WorkspaceId,
) -> anyhow::Result<()> {
    let label = dock_window_label(workspace_id);
    let restored = if let Some(context) = app.try_state::<WindowContext>() {
        let workspace_owned = workspace_id.clone();
        context
            .server
            .core
            .call_blocking(move |core| core.ensure_dock_window_token(&workspace_owned))??;
        let workspace_state = workspace_id.clone();
        context
            .server
            .core
            .call_blocking(move |core| core.workspace_dock_window_state(&workspace_state))
            .unwrap_or(None)
    } else {
        None
    };
    if let Some(window) = app.get_webview_window(&label) {
        crate::window::focus_window(&window);
        return Ok(());
    }
    let monitors = super::host::available_monitor_rects(app);
    let placement = restored
        .and_then(|state| restore_main_window_state(&state, &monitors))
        .map(|mut state| {
            state.w = state.w.max(DOCK_WINDOW_MIN_WIDTH);
            state.h = state.h.max(DOCK_WINDOW_MIN_HEIGHT);
            state
        });
    let dock_config = if let Some(context) = app.try_state::<WindowContext>() {
        let workspace_owned = workspace_id.clone();
        context
            .server
            .core
            .call_blocking(move |core| core.get_dock(&workspace_owned))
            .ok()
            .and_then(|result| result.ok())
            .unwrap_or_default()
    } else {
        DockConfig::default()
    };
    let workspace_name = if let Some(context) = app.try_state::<WindowContext>() {
        let workspace_owned = workspace_id.clone();
        context
            .server
            .core
            .call_blocking(move |core| core.workspace_display_name(&workspace_owned))
            .unwrap_or_else(|_| workspace_id.as_str().to_string())
    } else {
        workspace_id.as_str().to_string()
    };
    let window_title = format!(
        "{} · {}",
        super::label(app, "labels.dock_window_title"),
        workspace_name
    );
    let window = match super::build_host_window(
        app,
        super::HostWindowOptions {
            label: label.clone(),
            url: dock_window_url(port, workspace_id),
            title: window_title,
            width: DOCK_WINDOW_DEFAULT_WIDTH,
            height: DOCK_WINDOW_DEFAULT_HEIGHT,
            min_size: Some((DOCK_WINDOW_MIN_WIDTH, DOCK_WINDOW_MIN_HEIGHT)),
            placement,
            dock: Some(super::DockWindowOptions {
                titlebar: dock_config.titlebar,
                transparent: dock_config.transparent,
            }),
        },
    ) {
        Ok(value) => value,
        Err(error) => {
            let workspace_owned = workspace_id.clone();
            super::spawn_core_task(app, "dock.window.destroyed", move |core| {
                core.handle_dock_window_destroyed(&workspace_owned);
            });
            return Err(error);
        }
    };
    attach_dock_window_events(app, &window, workspace_id, &label);
    Ok(())
}

// 绑定 Dock 窗口事件：移动/缩放防抖保存几何，销毁时保存并恢复主窗内嵌形态。
fn attach_dock_window_events(
    app: &AppHandle,
    window: &WebviewWindow,
    workspace_id: &WorkspaceId,
    label: &str,
) {
    let track = Arc::new(Mutex::new(DockPlacementTrack {
        rect: read_window_rect(window),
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
            schedule_dock_state_save(&app_handle, &workspace_owned, &window_owned, &track);
        }
        WindowEvent::Destroyed => {
            if let Some(state) = flush_dock_state(&app_handle, &label_owned, &track) {
                let app_for_save = app_handle.clone();
                let workspace_for_save = workspace_owned.clone();
                tauri::async_runtime::spawn(async move {
                    save_dock_window_state(&app_for_save, &workspace_for_save, state).await;
                });
            }
            let workspace_for_destroy = workspace_owned.clone();
            super::spawn_core_task(&app_handle, "dock.window.destroyed", move |core| {
                core.handle_dock_window_destroyed(&workspace_for_destroy);
            });
            crate::tray::refresh_menu(&app_handle);
        }
        _ => {}
    });
}

// 读取窗口当前逻辑几何；失败返回 None。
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

// 记录最新几何并安排 300ms 防抖保存；新事件到来时旧任务自动失效。
fn schedule_dock_state_save(
    app: &AppHandle,
    workspace_id: &WorkspaceId,
    window: &WebviewWindow,
    track: &Arc<Mutex<DockPlacementTrack>>,
) {
    let state = {
        let mut guard = lock_recover(track);
        if let Some(rect) = read_window_rect(window) {
            guard.rect = Some(rect);
        }
        let Some(rect) = guard.rect else {
            return;
        };
        guard.generation = guard.generation.wrapping_add(1);
        (
            MainWindowState {
                x: rect.0,
                y: rect.1,
                w: rect.2,
                h: rect.3,
                maximized: false,
            },
            guard.generation,
        )
    };
    let app_handle = app.clone();
    let workspace_owned = workspace_id.clone();
    let track_owned = Arc::clone(track);
    let (state, generation) = state;
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(DOCK_STATE_SAVE_DEBOUNCE_MS)).await;
        let still_current = {
            let guard = lock_recover(&track_owned);
            guard.generation == generation
        };
        if !still_current {
            return;
        }
        save_dock_window_state(&app_handle, &workspace_owned, state).await;
    });
}

// 读取最后几何并让未执行防抖任务失效。
fn flush_dock_state(
    app: &AppHandle,
    label: &str,
    track: &Arc<Mutex<DockPlacementTrack>>,
) -> Option<MainWindowState> {
    let mut guard = lock_recover(track);
    guard.generation = guard.generation.wrapping_add(1);
    if let Some(window) = app.get_webview_window(label)
        && let Some(rect) = read_window_rect(&window)
    {
        guard.rect = Some(rect);
    }
    let rect = guard.rect?;
    Some(MainWindowState {
        x: rect.0,
        y: rect.1,
        w: rect.2,
        h: rect.3,
        maximized: false,
    })
}

/// 实时应用独立 Dock 窗口外观：系统标题栏、Webview 背景与 Windows 原生毛玻璃。
pub(super) fn apply_dock_window_appearance(
    app: &AppHandle,
    workspace_id: &WorkspaceId,
    titlebar: bool,
    _transparent: bool,
) {
    let label = dock_window_label(workspace_id);
    let Some(window) = app.get_webview_window(&label) else {
        return;
    };
    if let Err(error) = window.set_decorations(titlebar) {
        log_apply_failure(app, workspace_id, "titlebar", error.to_string().as_str());
    }
    let background = super::appearance::background_color(true);
    if let Err(error) = window.set_background_color(Some(background)) {
        log_apply_failure(app, workspace_id, "transparent", error.to_string().as_str());
    }
}

// 外观实时应用失败只记系统日志，不阻断配置保存与窗口运行。
fn log_apply_failure(app: &AppHandle, workspace_id: &WorkspaceId, field: &str, message: &str) {
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.logger().log_system(
            "warn",
            Some(workspace_id),
            None,
            "window.dock",
            "APPLY_FAILED",
            Some(format!("{field}: {message}").as_str()),
        );
    }
}

// 写入 workspace.json 的 dock_window；失败只记系统日志，不阻断窗口关闭。
async fn save_dock_window_state(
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
        .call(move |core| core.save_workspace_dock_window_state(&workspace_owned, state))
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
        "workspace.dock",
        "SAVE_FAILED",
        Some(error.to_string().as_str()),
    );
}
