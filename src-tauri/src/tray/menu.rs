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
use cogx_core::contract::UiLanguage;

use super::actions::handle_action;
use super::model::{
    MENU_NOOP, MENU_QUIT, MENU_SHOW_CONTROL, TRAY_ID, TrayWorkspace, build_model, parse_menu_id,
    split_tray_workspaces, workspace_menu_id,
};

/// 创建常驻托盘图标与首版菜单；失败时返回错误由启动流程记录。
pub fn create_tray(app: &AppHandle) -> anyhow::Result<()> {
    let menu = build_menu(app)?;
    let icon =
        tauri::image::Image::from_bytes(include_bytes!("../../../assets/system/icons/32x32.png"))?;
    let builder = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("CogX")
        .menu(&menu)
        .on_menu_event(|app, event| {
            let action = parse_menu_id(event.id.as_ref());
            handle_action(app, action);
        })
        .on_tray_icon_event(|tray, event| {
            if crate::platform::tray::is_wake_click(&event) {
                wake_main_window(tray.app_handle());
            }
        });
    let builder = crate::platform::tray::configure_click_policy(builder);
    builder.build(app)?;
    Ok(())
}

// 托盘左键唤起主窗：优先第一个工作区主窗，其次控制中心，都没有时打开控制中心。
fn wake_main_window(app: &AppHandle) {
    let windows = app.webview_windows();
    let labels: Vec<String> = windows.keys().cloned().collect();
    if let Some(target) = select_wake_window_label(&labels)
        && let Some(window) = windows.get(&target)
    {
        crate::window::focus_window(window);
        return;
    }
    let context = app.state::<WindowContext>();
    if let Err(error) = window::ensure_control_window(app, context.port) {
        window::log_failure(
            app,
            "tray.show_control",
            format!("failed to show control window from tray: {error}").as_str(),
        );
    }
}

/// 选择托盘左键唤起的目标窗口标签：工作区主窗优先，其次控制中心，都没有返回 None。
pub(super) fn select_wake_window_label(labels: &[String]) -> Option<String> {
    let mut workspace_labels: Vec<&String> = labels
        .iter()
        .filter(|label| cogx_core::address::is_workspace_label(label))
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
            window::log_failure(
                app,
                "tray.refresh_menu",
                format!("failed to rebuild tray menu: {error}").as_str(),
            );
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

// 按当前模型与共享字典构建原生菜单：工作区（溢出收进更多）→ 分隔线 → 控制中心 → 退出 CogX。
// 固定顺序：第一项是工作区（无工作区时为禁用的占位项），最后一项是退出，控制中心固定在倒数第二项。
fn build_menu(app: &AppHandle) -> anyhow::Result<Menu<Wry>> {
    let context = app.state::<WindowContext>();
    let model = build_model(&context);
    let language = context
        .server
        .core
        .call_blocking(|core| core.current_language())
        .ok()
        .flatten()
        .unwrap_or_default();
    let text = |key: &str| crate::i18n::text(language, key);
    let menu = Menu::new(app)?;
    let (visible, overflow) = split_tray_workspaces(&model.workspaces);
    if visible.is_empty() {
        let empty = MenuItem::with_id(
            app,
            MENU_NOOP,
            text("labels.tray_workspace_empty"),
            false,
            None::<&str>,
        )?;
        menu.append(&empty)?;
    }
    for workspace in &visible {
        menu.append(&workspace_item(app, language, workspace)?)?;
    }
    if !overflow.is_empty() {
        let more = Submenu::new(app, text("labels.tray_more"), true)?;
        for workspace in &overflow {
            more.append(&workspace_item(app, language, workspace)?)?;
        }
        menu.append(&more)?;
    }
    let separator = PredefinedMenuItem::separator(app)?;
    let show_control = MenuItem::with_id(
        app,
        MENU_SHOW_CONTROL,
        text("labels.tray_show_control"),
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, MENU_QUIT, text("labels.tray_quit"), true, None::<&str>)?;
    menu.append(&separator)?;
    menu.append(&show_control)?;
    menu.append(&quit)?;
    Ok(menu)
}

// 构造单个工作区菜单项：已打开的工作区在名称后追加状态标注。
fn workspace_item(
    app: &AppHandle,
    language: UiLanguage,
    workspace: &TrayWorkspace,
) -> anyhow::Result<MenuItem<Wry>> {
    let text = if workspace.open {
        crate::i18n::text_with(
            language,
            "labels.tray_workspace_open",
            &[("name", workspace.name.as_str())],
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
    Ok(item)
}
