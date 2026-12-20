//! 系统托盘：常驻图标、工作区切换、Solo 挂件显示/隐藏与穿透恢复。

use tauri::AppHandle;
use tauri::Manager;
use tauri::Wry;
use tauri::menu::Menu;
use tauri::menu::MenuItem;
use tauri::menu::PredefinedMenuItem;
use tauri::menu::Submenu;
use tauri::tray::TrayIconBuilder;

use cogx_core::contract::WorkspaceId;

use crate::window;
use crate::window::WindowContext;

/// 托盘图标与菜单固定标识。
const TRAY_ID: &str = "cogx-tray";
/// 工作区主窗标签前缀，用于托盘左键优先唤起工作区主窗。
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
const WORKSPACE_WINDOW_PREFIX: &str = "workspace-";
const MENU_SHOW_CONTROL: &str = "show-control";
const MENU_SHOW_ALL: &str = "solos:show-all";
const MENU_HIDE_ALL: &str = "solos:hide-all";
const MENU_CLEAR_CLICK: &str = "solos:clear-click";
const MENU_QUIT: &str = "quit";
const MENU_NOOP: &str = "noop";

/// 一条托盘菜单事件解析后的动作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayAction {
    /// 显示/聚焦控制中心窗口。
    ShowControl,
    /// 打开/聚焦指定工作区。
    OpenWorkspace(String),
    /// 显示全部 Solo 挂件。
    ShowAllSolos,
    /// 隐藏全部 Solo 挂件。
    HideAllSolos,
    /// 关闭全部挂件的鼠标穿透，让用户能重新点回窗口。
    ClearClickThrough,
    /// 显示指定插件域的挂件。
    SoloShow(String),
    /// 隐藏指定插件域的挂件。
    SoloHide(String),
    /// 切换指定挂件的置顶状态。
    SoloTopToggle(String),
    /// 切换指定挂件的鼠标穿透状态。
    SoloClickToggle(String),
    /// 关闭指定挂件的 Solo 窗口。
    SoloClose(String),
    /// 退出整个应用。
    Quit,
    /// 分隔符、禁用项或未知标识。
    Unknown,
}

/// 托盘菜单所需的只读工作区条目。
#[derive(Debug, Clone, PartialEq, Eq)]
struct TrayWorkspace {
    workspace_id: String,
    name: String,
    open: bool,
}

/// 托盘菜单所需的只读挂件条目。
#[derive(Debug, Clone, PartialEq, Eq)]
struct TraySolo {
    domain: String,
    title: String,
    always_on_top: bool,
    click_through: bool,
    visible: bool,
}

/// 托盘菜单模型：纯数据，便于计算刷新指纹与单测。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct TrayModel {
    workspaces: Vec<TrayWorkspace>,
    solos: Vec<TraySolo>,
}

impl TrayModel {
    /// 生成用于判断托盘菜单是否需要重建的指纹字符串。
    fn fingerprint(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        for workspace in &self.workspaces {
            parts.push(format!(
                "w:{}:{}:{}",
                workspace.workspace_id, workspace.name, workspace.open
            ));
        }
        for solo in &self.solos {
            parts.push(format!(
                "s:{}:{}:{}:{}:{}",
                solo.domain, solo.title, solo.always_on_top, solo.click_through, solo.visible
            ));
        }
        parts.join("|")
    }
}

// 解析菜单项标识为动作；格式固定，便于纯单测。
fn parse_menu_id(id: &str) -> TrayAction {
    if id == MENU_SHOW_CONTROL {
        return TrayAction::ShowControl;
    }
    if id == MENU_SHOW_ALL {
        return TrayAction::ShowAllSolos;
    }
    if id == MENU_HIDE_ALL {
        return TrayAction::HideAllSolos;
    }
    if id == MENU_CLEAR_CLICK {
        return TrayAction::ClearClickThrough;
    }
    if id == MENU_QUIT {
        return TrayAction::Quit;
    }
    if let Some(rest) = id.strip_prefix("workspace:") {
        if !rest.is_empty() {
            return TrayAction::OpenWorkspace(rest.to_string());
        }
        return TrayAction::Unknown;
    }
    if let Some(rest) = id.strip_prefix("solo:") {
        let mut pieces = rest.rsplitn(2, ':');
        let action = pieces.next().unwrap_or_default();
        let domain = pieces.next().unwrap_or_default();
        if domain.is_empty() {
            return TrayAction::Unknown;
        }
        return match action {
            "show" => TrayAction::SoloShow(domain.to_string()),
            "hide" => TrayAction::SoloHide(domain.to_string()),
            "toggle-top" => TrayAction::SoloTopToggle(domain.to_string()),
            "toggle-click" => TrayAction::SoloClickToggle(domain.to_string()),
            "close" => TrayAction::SoloClose(domain.to_string()),
            _ => TrayAction::Unknown,
        };
    }
    TrayAction::Unknown
}

// 生成工作区菜单项标识。
fn workspace_menu_id(workspace_id: &str) -> String {
    format!("workspace:{workspace_id}")
}

// 生成挂件菜单项标识。
fn solo_menu_id(domain: &str, action: &str) -> String {
    format!("solo:{domain}:{action}")
}

/// 创建常驻托盘图标与首版菜单；失败时返回错误由启动流程记录。
pub fn create_tray(app: &AppHandle) -> anyhow::Result<()> {
    let menu = build_menu(app)?;
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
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

// 选择托盘左键唤起的目标窗口标签：工作区主窗优先，其次控制中心，都没有返回 None。
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn select_wake_window_label(labels: &[String]) -> Option<String> {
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

// 从窗口上下文组装托盘模型：工作区按登记顺序、挂件按标题排序。
fn build_model(context: &WindowContext) -> TrayModel {
    let mut workspaces: Vec<TrayWorkspace> = Vec::new();
    if let Ok(list) = context.server.list_workspaces() {
        for workspace in list {
            workspaces.push(TrayWorkspace {
                workspace_id: workspace.workspace_id.as_str().to_string(),
                name: workspace.name,
                open: workspace.open,
            });
        }
    }
    let mut solos: Vec<TraySolo> = Vec::new();
    {
        let guard = match context.solos.lock() {
            Ok(value) => value,
            Err(poisoned) => poisoned.into_inner(),
        };
        for entry in guard.values() {
            solos.push(TraySolo {
                domain: entry.domain.clone(),
                title: entry.title.clone(),
                always_on_top: entry.always_on_top,
                click_through: entry.click_through,
                visible: entry.visible,
            });
        }
    }
    solos.sort_by(|left, right| left.domain.cmp(&right.domain));
    TrayModel { workspaces, solos }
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

// 执行托盘菜单动作；窗口层操作统一在主线程触发。
fn handle_action(app: &AppHandle, action: TrayAction) {
    match action {
        TrayAction::ShowControl => {
            let context = app.state::<WindowContext>();
            if let Err(error) = window::ensure_control_window(app, context.port) {
                eprintln!("[cogx] failed to show control window: {error}");
            }
        }
        TrayAction::OpenWorkspace(raw_id) => {
            if let Ok(workspace_id) = WorkspaceId::parse(&raw_id) {
                let context = app.state::<WindowContext>();
                if let Err(error) = context.server.open_workspace(&workspace_id) {
                    eprintln!("[cogx] failed to open workspace from tray: {error}");
                }
            }
        }
        TrayAction::ShowAllSolos => set_all_visible(app, true),
        TrayAction::HideAllSolos => set_all_visible(app, false),
        TrayAction::ClearClickThrough => clear_click_through(app),
        TrayAction::SoloShow(domain) => set_solo_visible(app, &domain, true),
        TrayAction::SoloHide(domain) => set_solo_visible(app, &domain, false),
        TrayAction::SoloTopToggle(domain) => toggle_always_on_top(app, &domain),
        TrayAction::SoloClickToggle(domain) => toggle_click_through(app, &domain),
        TrayAction::SoloClose(domain) => {
            window::close_solo_window(app, &domain);
            refresh_menu(app);
        }
        TrayAction::Quit => app.exit(0),
        TrayAction::Unknown => {}
    }
}

// 统一显示或隐藏全部挂件，并同步登记状态。
fn set_all_visible(app: &AppHandle, visible: bool) {
    let domains: Vec<String> = {
        let context = app.state::<WindowContext>();
        let mut solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut domains: Vec<String> = Vec::new();
        for (domain, entry) in solos.iter_mut() {
            entry.visible = visible;
            domains.push(domain.clone());
        }
        domains
    };
    for domain in domains {
        set_solo_window_visible(app, &domain, visible);
    }
    refresh_menu(app);
}

// 设置单个挂件可见性并更新登记。
fn set_solo_visible(app: &AppHandle, domain: &str, visible: bool) {
    {
        let context = app.state::<WindowContext>();
        let mut solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(entry) = solos.get_mut(domain) {
            entry.visible = visible;
        }
    }
    set_solo_window_visible(app, domain, visible);
    refresh_menu(app);
}

// 找到挂件窗口并执行显示/隐藏。
fn set_solo_window_visible(app: &AppHandle, domain: &str, visible: bool) {
    let label = {
        let context = app.state::<WindowContext>();
        let solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match solos.get(domain) {
            Some(entry) => entry.label.clone(),
            None => return,
        }
    };
    if let Some(window) = app.get_webview_window(&label) {
        if visible {
            let _ = window.show();
            let _ = window.set_focus();
        } else {
            let _ = window.hide();
        }
    }
}

// 关闭所有挂件的鼠标穿透，让用户重新获得点击能力。
fn clear_click_through(app: &AppHandle) {
    let targets: Vec<(String, WorkspaceId)> = {
        let context = app.state::<WindowContext>();
        let mut solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let mut targets: Vec<(String, WorkspaceId)> = Vec::new();
        for (domain, entry) in solos.iter_mut() {
            if entry.click_through {
                entry.click_through = false;
                targets.push((domain.clone(), entry.workspace_id.clone()));
            }
        }
        targets
    };
    for (domain, workspace_id) in &targets {
        apply_click_through(app, domain, false);
        window::save_entry_state(app, domain);
        let context = app.state::<WindowContext>();
        context.server.notify_plugins_changed(workspace_id);
    }
    refresh_menu(app);
}

// 切换单个挂件的置顶状态并落盘。
fn toggle_always_on_top(app: &AppHandle, domain: &str) {
    let (next, workspace_id, label) = {
        let context = app.state::<WindowContext>();
        let mut solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match solos.get_mut(domain) {
            Some(entry) => {
                entry.always_on_top = !entry.always_on_top;
                (
                    entry.always_on_top,
                    entry.workspace_id.clone(),
                    entry.label.clone(),
                )
            }
            None => return,
        }
    };
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.set_always_on_top(next);
    }
    window::save_entry_state(app, domain);
    let context = app.state::<WindowContext>();
    context.server.notify_plugins_changed(&workspace_id);
    refresh_menu(app);
}

// 切换单个挂件的鼠标穿透状态并落盘。
fn toggle_click_through(app: &AppHandle, domain: &str) {
    let (next, workspace_id) = {
        let context = app.state::<WindowContext>();
        let mut solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match solos.get_mut(domain) {
            Some(entry) => {
                entry.click_through = !entry.click_through;
                (entry.click_through, entry.workspace_id.clone())
            }
            None => return,
        }
    };
    apply_click_through(app, domain, next);
    window::save_entry_state(app, domain);
    let context = app.state::<WindowContext>();
    context.server.notify_plugins_changed(&workspace_id);
    refresh_menu(app);
}

// 对挂件窗口应用鼠标穿透设置。
fn apply_click_through(app: &AppHandle, domain: &str, enabled: bool) {
    let label = {
        let context = app.state::<WindowContext>();
        let mut solos = match context.solos.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match solos.get_mut(domain) {
            Some(entry) => {
                entry.click_through = enabled;
                entry.label.clone()
            }
            None => return,
        }
    };
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.set_ignore_cursor_events(enabled);
    }
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::TrayAction;
    use super::TrayModel;
    use super::TraySolo;
    use super::TrayWorkspace;
    use super::parse_menu_id;
    use super::select_wake_window_label;

    // 覆盖：托盘左键优先唤起工作区主窗，其次控制中心，没有窗口时返回 None。
    #[test]
    fn selects_wake_window_label_by_priority() {
        let labels = vec![
            "control".to_string(),
            "workspace-w-01".to_string(),
            "workspace-w-00".to_string(),
            "dock-w-00".to_string(),
            "notify-n-1".to_string(),
        ];
        assert_eq!(
            select_wake_window_label(&labels).as_deref(),
            Some("workspace-w-00")
        );
        let control_only = vec!["control".to_string(), "dialog".to_string()];
        assert_eq!(
            select_wake_window_label(&control_only).as_deref(),
            Some("control")
        );
        let none = vec!["dialog".to_string()];
        assert_eq!(select_wake_window_label(&none), None);
    }

    // 覆盖：菜单项标识正确解析为托盘动作，未知与空域返回 Unknown。
    #[test]
    fn parses_tray_menu_ids() {
        assert_eq!(parse_menu_id("show-control"), TrayAction::ShowControl);
        assert_eq!(parse_menu_id("solos:show-all"), TrayAction::ShowAllSolos);
        assert_eq!(parse_menu_id("solos:hide-all"), TrayAction::HideAllSolos);
        assert_eq!(
            parse_menu_id("solos:clear-click"),
            TrayAction::ClearClickThrough
        );
        assert_eq!(parse_menu_id("quit"), TrayAction::Quit);
        assert_eq!(
            parse_menu_id("workspace:w-00"),
            TrayAction::OpenWorkspace("w-00".to_string())
        );
        assert_eq!(
            parse_menu_id("solo:pet.local.w-00:show"),
            TrayAction::SoloShow("pet.local.w-00".to_string())
        );
        assert_eq!(
            parse_menu_id("solo:pet.local.w-00:hide"),
            TrayAction::SoloHide("pet.local.w-00".to_string())
        );
        assert_eq!(
            parse_menu_id("solo:pet.local.w-00:toggle-top"),
            TrayAction::SoloTopToggle("pet.local.w-00".to_string())
        );
        assert_eq!(
            parse_menu_id("solo:pet.local.w-00:toggle-click"),
            TrayAction::SoloClickToggle("pet.local.w-00".to_string())
        );
        assert_eq!(
            parse_menu_id("solo:pet.local.w-00:close"),
            TrayAction::SoloClose("pet.local.w-00".to_string())
        );
        assert_eq!(parse_menu_id("workspace:"), TrayAction::Unknown);
        assert_eq!(parse_menu_id("solo::show"), TrayAction::Unknown);
        assert_eq!(parse_menu_id("solo:dom:unknown"), TrayAction::Unknown);
        assert_eq!(parse_menu_id("noop"), TrayAction::Unknown);
    }

    // 覆盖：模型指纹对工作区/挂件状态变化敏感，相同状态输出稳定。
    #[test]
    fn fingerprints_tray_model_changes() {
        let base = TrayModel {
            workspaces: vec![TrayWorkspace {
                workspace_id: "w-00".to_string(),
                name: "工作区".to_string(),
                open: true,
            }],
            solos: vec![TraySolo {
                domain: "pet.local.w-00".to_string(),
                title: "桌宠".to_string(),
                always_on_top: false,
                click_through: false,
                visible: true,
            }],
        };
        assert_eq!(base.fingerprint(), base.clone().fingerprint());

        let mut changed = base.clone();
        changed.solos[0].click_through = true;
        assert_ne!(base.fingerprint(), changed.fingerprint());

        let mut hidden = base.clone();
        hidden.solos[0].visible = false;
        assert_ne!(base.fingerprint(), hidden.fingerprint());
    }
}
