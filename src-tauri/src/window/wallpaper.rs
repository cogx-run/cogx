//! 壁纸镜像窗口：按显示器创建/复用无边框全屏窗口，贴到桌面层并监听销毁收尾。

use cogx_core::address::wallpaper_url;
use cogx_core::address::wallpaper_window_label;
use cogx_core::contract::PluginId;
use cogx_core::contract::WorkspaceId;
use tauri::AppHandle;
use tauri::Manager;
use tauri::WebviewUrl;
use tauri::WebviewWindow;
use tauri::WebviewWindowBuilder;
use tauri::WindowEvent;

use super::WindowContext;

/// 打开或复用指定显示器的壁纸镜像窗口：窗口已存在时直接导航到新镜像地址，避免重建闪烁。
pub(super) fn ensure_wallpaper_window(app: &AppHandle, request: WallpaperOpenRequest) {
    let label = wallpaper_window_label(&request.display_id);
    let port = super::current_port(app);
    let url_text = wallpaper_url(port, &request.domain, request.scale_percent);
    let url = match url_text.parse::<tauri::Url>() {
        Ok(value) => value,
        Err(error) => {
            log_failure(
                app,
                "window.wallpaper.url",
                format!("invalid wallpaper url {url_text}: {error}").as_str(),
            );
            rollback_wallpaper(app, &request.display_id, &label);
            return;
        }
    };
    if let Some(window) = app.get_webview_window(&label) {
        if let Err(error) = window.navigate(url) {
            log_failure(
                app,
                "window.wallpaper.navigate",
                format!("failed to navigate wallpaper window: {error}").as_str(),
            );
        }
        return;
    }
    let monitors = crate::platform::display::list_monitors(Some(app));
    let Some(monitor) = monitors
        .into_iter()
        .find(|item| item.display_id == request.display_id)
    else {
        log_failure(
            app,
            "window.wallpaper.display",
            format!("display is unavailable: {}", request.display_id).as_str(),
        );
        rollback_wallpaper(app, &request.display_id, &label);
        return;
    };
    let scale = if monitor.scale_factor > 0.0 {
        monitor.scale_factor
    } else {
        1.0
    };
    let logical_x = f64::from(monitor.x) / scale;
    let logical_y = f64::from(monitor.y) / scale;
    let logical_width = f64::from(monitor.width) / scale;
    let logical_height = f64::from(monitor.height) / scale;
    let title = request.title.clone();
    let built = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(url))
        .title(title.as_str())
        .inner_size(logical_width, logical_height)
        .position(logical_x, logical_y)
        .decorations(false)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .shadow(false)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .transparent(false)
        .background_color(super::appearance::background_color(false))
        .browser_accelerator_keys(false)
        .zoom_hotkeys_enabled(false)
        .disable_drag_drop_handler()
        .build();
    let window = match built {
        Ok(value) => value,
        Err(error) => {
            log_failure(
                app,
                "window.wallpaper.create",
                format!("failed to create wallpaper window: {error}").as_str(),
            );
            rollback_wallpaper(app, &request.display_id, &label);
            return;
        }
    };
    let _ = window.set_ignore_cursor_events(true);
    let attach_note = match crate::platform::wallpaper::attach_desktop_window(
        &window,
        (monitor.x, monitor.y, monitor.width, monitor.height),
    ) {
        Ok(note) => note,
        Err(error) => {
            log_failure(
                app,
                "window.wallpaper.attach",
                format!("failed to attach wallpaper desktop layer: {error}").as_str(),
            );
            format!("attach-failed:{error}")
        }
    };
    // 完成嵌入与定位后再显示，避免顶层窗口闪现或盖住桌面。
    let _ = window.show();
    attach_wallpaper_events(app, &window, &request.display_id, &label);
    if let Some(context) = app.try_state::<WindowContext>() {
        context.server.logger().log_system(
            "info",
            Some(&request.workspace_id),
            Some(&request.plugin_id),
            "window.wallpaper",
            "OPENED",
            Some(
                format!(
                    "display={} label={label} attach={attach_note}",
                    request.display_id
                )
                .as_str(),
            ),
        );
    }
}

/// 壁纸窗口打开参数集合。
pub(super) struct WallpaperOpenRequest {
    /// 所属工作区短 ID。
    pub(super) workspace_id: WorkspaceId,
    /// 承载插件标识。
    pub(super) plugin_id: PluginId,
    /// 镜像独立域。
    pub(super) domain: String,
    /// 显示器短 ID。
    pub(super) display_id: String,
    /// 窗口标题。
    pub(super) title: String,
    /// 整体缩放比例（百分比）。
    pub(super) scale_percent: u32,
}

/// 关闭指定显示器的壁纸窗口；窗口不存在时直接回滚 Core 运行状态。
pub(super) fn close_wallpaper_window(app: &AppHandle, window_label: &str) {
    if let Some(window) = app.get_webview_window(window_label) {
        let _ = window.close();
        return;
    }
    if let Some(display_id) = window_label.strip_prefix(cogx_core::address::WALLPAPER_LABEL_PREFIX)
    {
        rollback_wallpaper(app, display_id, window_label);
    }
}

/// 实时应用壁纸整体缩放比例：调用页面内注入脚本暴露的缩放函数。
pub(super) fn apply_wallpaper_scale(app: &AppHandle, window_label: &str, scale_percent: u32) {
    let Some(window) = app.get_webview_window(window_label) else {
        return;
    };
    let script = format!(
        "window.__cogxWallpaperSetScale && window.__cogxWallpaperSetScale({scale_percent});"
    );
    let _ = window.eval(script);
}

// 监听壁纸窗口销毁：通知 Core 清理镜像实例并同步运行标记。
fn attach_wallpaper_events(app: &AppHandle, window: &WebviewWindow, display_id: &str, label: &str) {
    let app_handle = app.clone();
    let display_owned = display_id.to_string();
    let label_owned = label.to_string();
    window.on_window_event(move |event| {
        if !matches!(event, WindowEvent::Destroyed) {
            return;
        }
        let display_for_task = display_owned.clone();
        let label_for_task = label_owned.clone();
        super::spawn_core_task(&app_handle, "wallpaper.window.close", move |core| {
            core.handle_wallpaper_window_closed(&display_for_task, &label_for_task);
        });
    });
}

// 窗口创建失败或窗口丢失时回滚 Core 里的镜像实例与运行标记。
fn rollback_wallpaper(app: &AppHandle, display_id: &str, window_label: &str) {
    let display_owned = display_id.to_string();
    let label_owned = window_label.to_string();
    super::spawn_core_task(app, "wallpaper.window.rollback", move |core| {
        core.handle_wallpaper_window_closed(&display_owned, &label_owned);
    });
}

// 窗口层与托盘操作失败写系统日志。
fn log_failure(app: &AppHandle, event: &str, detail: &str) {
    super::log_failure(app, event, detail);
}
