//! 托盘图标与菜单构建、刷新与左键唤醒。

use tauri::AppHandle;
use tauri::Manager;
use tauri::Wry;
use tauri::menu::Menu;
use tauri::menu::MenuItem;
use tauri::menu::PredefinedMenuItem;
use tauri::menu::Submenu;
use tauri::tray::TrayIconBuilder;

use crate::window;
use crate::window::WindowContext;

use super::actions::handle_action;
use super::model::{
    MENU_CLEAR_CLICK, MENU_HIDE_ALL, MENU_NOOP, MENU_QUIT, MENU_SHOW_ALL, MENU_SHOW_CONTROL,
    TRAY_ID, WORKSPACE_WINDOW_PREFIX, build_model, parse_menu_id, solo_menu_id, workspace_menu_id,
};

/// 创建常驻托盘图标与首版菜单；失败时返回错误由启动流程记录。
pub fn create_tray(app: &AppHandle) -> anyhow::Result<()> {
    let menu = build_menu(app)?;
    let icon = tauri::image::Image::from_bytes(include_bytes!("../../icons/32x32.png"))?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("CogX")
        .menu(&menu)
        .on_menu_event(|app, event| {
            let action = parse_menu_id(event.id.as_ref());
            handle_action(app, action);
        })
        .on_tray_icon_event(|_tray, event| {
            // Windows 左键唤起主窗；macOS 与 Linux 继续由系统/菜单处理。
            #[cfg(target_os = "windows")]
            {
                handle_windows_tray_click(_tray.app_handle(), &event);
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = event;
            }
        });
    #[cfg(target_os = "macos")]
    {
        // macOS 左右键都出菜单。
        builder = builder
            .show_menu_on_left_click(true)
            .show_menu_on_right_click(true);
    }
    #[cfg(target_os = "windows")]
    {
        // Windows 左键留给主窗唤醒，右键出菜单。
        builder = builder
            .show_menu_on_left_click(false)
            .show_menu_on_right_click(true);
    }
    builder.build(app)?;
    Ok(())
}

// Windows 托盘左键抬起时唤起主窗；其它事件忽略。
#[cfg(target_os = "windows")]
fn handle_windows_tray_click(app: &AppHandle, event: &tauri::tray::TrayIconEvent) {
    if let tauri::tray::TrayIconEvent::Click {
        button: tauri::tray::MouseButton::Left,
        button_state: tauri::tray::MouseButtonState::Up,
        ..
    } = event
    {
        wake_main_window(app);
    }
}

// 托盘左键唤起主窗：优先第一个工作区主窗，其次控制中心，都没有时打开控制中心。
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn wake_main_window(app: &AppHandle) {
    let windows = app.webview_windows();
    let labels: Vec<String> = windows.keys().cloned().collect();
    if let Some(target) = select_wake_window_label(&labels)
        && let Some(window) = windows.get(&target)
    {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return;
    }
    let context = app.state::<WindowContext>();
    if let Err(error) = window::ensure_control_window(app, context.port) {
        eprintln!("[cogx] failed to show control window from tray: {error}");
    }
}

/// 选择托盘左键唤起的目标窗口标签：工作区主窗优先，其次控制中心，都没有返回 None。
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(super) fn select_wake_window_label(labels: &[String]) -> Option<String> {
    let mut workspace_labels: Vec<&String> = labels
        .iter()
        .filter(|label| label.starts_with(WORKSPACE_WINDOW_PREFIX))
        .collect();
    workspace_labels.sort();
    if let Some(label) = workspace_labels.first() {
        return Some((*label).clone());
    }
    if labels
        .iter()
        .any(|label| label == window::CONTROL_WINDOW_LABEL)
    {
        return Some(window::CONTROL_WINDOW_LABEL.to_string());
    }
    None
}

/// 重建托盘菜单；仅在模型变化或动作执行后调用。
pub fn refresh_menu(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    match build_menu(app) {
        Ok(menu) => {
            let _ = tray.set_menu(Some(menu));
        }
        Err(error) => {
            eprintln!("[cogx] failed to rebuild tray menu: {error}");
        }
    }
}

/// 读取当前托盘模型指纹，供定时刷新比较是否变化。
pub fn menu_fingerprint(app: &AppHandle) -> String {
    match app.try_state::<WindowContext>() {
        Some(context) => build_model(&context).fingerprint(),
        None => String::new(),
    }
}

// 按当前模型与前端下发的文案构建原生菜单。
fn build_menu(app: &AppHandle) -> anyhow::Result<Menu<Wry>> {
    let context = app.state::<WindowContext>();
    let model = build_model(&context);
    let labels = context.server.ui_labels();
    let show_control = MenuItem::with_id(
        app,
        MENU_SHOW_CONTROL,
        labels.tray_show_control.as_str(),
        true,
        None::<&str>,
    )?;

    let workspace_menu = Submenu::new(app, labels.tray_workspace_menu.as_str(), true)?;
    if model.workspaces.is_empty() {
        let empty = MenuItem::with_id(
            app,
            MENU_NOOP,
            labels.tray_workspace_empty.as_str(),
            false,
            None::<&str>,
        )?;
        workspace_menu.append(&empty)?;
    } else {
        for workspace in &model.workspaces {
            let text = if workspace.open {
                cogx_core::contract::UiLabels::format_template(
                    &labels.tray_workspace_open,
                    "{name}",
                    &workspace.name,
                )
            } else {
                workspace.name.clone()
            };
            let item = MenuItem::with_id(
                app,
                workspace_menu_id(&workspace.workspace_id),
                text,
                true,
                None::<&str>,
            )?;
            workspace_menu.append(&item)?;
        }
    }

    let solo_menu = Submenu::new(app, labels.tray_solo_menu.as_str(), true)?;
    let show_all = MenuItem::with_id(
        app,
        MENU_SHOW_ALL,
        labels.tray_show_all.as_str(),
        true,
        None::<&str>,
    )?;
    let hide_all = MenuItem::with_id(
        app,
        MENU_HIDE_ALL,
        labels.tray_hide_all.as_str(),
        true,
        None::<&str>,
    )?;
    let clear_click = MenuItem::with_id(
        app,
        MENU_CLEAR_CLICK,
        labels.tray_clear_click_through.as_str(),
        true,
        None::<&str>,
    )?;
    solo_menu.append(&show_all)?;
    solo_menu.append(&hide_all)?;
    solo_menu.append(&clear_click)?;
    if model.solos.is_empty() {
        let empty = MenuItem::with_id(
            app,
            MENU_NOOP,
            labels.tray_solo_empty.as_str(),
            false,
            None::<&str>,
        )?;
        solo_menu.append(&empty)?;
    } else {
        solo_menu.append(&PredefinedMenuItem::separator(app)?)?;
        for solo in &model.solos {
            let (visible_id, visible_text) = if solo.visible {
                (
                    "hide",
                    cogx_core::contract::UiLabels::format_template(
                        &labels.tray_solo_hide,
                        "{title}",
                        &solo.title,
                    ),
                )
            } else {
                (
                    "show",
                    cogx_core::contract::UiLabels::format_template(
                        &labels.tray_solo_show,
                        "{title}",
                        &solo.title,
                    ),
                )
            };
            let visible_item = MenuItem::with_id(
                app,
                solo_menu_id(&solo.domain, visible_id),
                visible_text,
                true,
                None::<&str>,
            )?;
            solo_menu.append(&visible_item)?;

            let top_text = if solo.always_on_top {
                cogx_core::contract::UiLabels::format_template(
                    &labels.tray_solo_untop,
                    "{title}",
                    &solo.title,
                )
            } else {
                cogx_core::contract::UiLabels::format_template(
                    &labels.tray_solo_top,
                    "{title}",
                    &solo.title,
                )
            };
            let top_item = MenuItem::with_id(
                app,
                solo_menu_id(&solo.domain, "toggle-top"),
                top_text,
                true,
                None::<&str>,
            )?;
            solo_menu.append(&top_item)?;

            let click_text = if solo.click_through {
                cogx_core::contract::UiLabels::format_template(
                    &labels.tray_solo_click_disable,
                    "{title}",
                    &solo.title,
                )
            } else {
                cogx_core::contract::UiLabels::format_template(
                    &labels.tray_solo_click_enable,
                    "{title}",
                    &solo.title,
                )
            };
            let click_item = MenuItem::with_id(
                app,
                solo_menu_id(&solo.domain, "toggle-click"),
                click_text,
                true,
                None::<&str>,
            )?;
            solo_menu.append(&click_item)?;

            let close_item = MenuItem::with_id(
                app,
                solo_menu_id(&solo.domain, "close"),
                cogx_core::contract::UiLabels::format_template(
                    &labels.tray_solo_close,
                    "{title}",
                    &solo.title,
                ),
                true,
                None::<&str>,
            )?;
            solo_menu.append(&close_item)?;
        }
    }

    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(
        app,
        MENU_QUIT,
        labels.tray_quit.as_str(),
        true,
        None::<&str>,
    )?;
    let menu = Menu::with_items(
        app,
        &[
            &show_control,
            &workspace_menu,
            &solo_menu,
            &separator,
            &quit,
        ],
    )?;
    Ok(menu)
}
