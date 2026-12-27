//! 托盘动作执行：工作区/控制中心唤起、挂件显隐、置顶与鼠标穿透切换。

use tauri::AppHandle;
use tauri::Manager;

use cogx_core::contract::WorkspaceId;

use crate::window;
use crate::window::WindowContext;

use super::menu::refresh_menu;
use super::model::TrayAction;

/// 执行托盘菜单动作；窗口层操作统一在主线程触发。
pub(super) fn handle_action(app: &AppHandle, action: TrayAction) {
    match action {
        TrayAction::ShowControl => {
            let context = app.state::<WindowContext>();
            if let Err(error) = window::ensure_control_window(app, context.port) {
                window::log_failure(
                    app,
                    "tray.show_control",
                    format!("failed to show control window: {error}").as_str(),
                );
            }
        }
        TrayAction::OpenWorkspace(raw_id) => {
            if let Ok(workspace_id) = WorkspaceId::parse(&raw_id) {
                let context = app.state::<WindowContext>();
                let result = context
                    .server
                    .core
                    .call_blocking(move |core| core.open_workspace(&workspace_id));
                let error = match result {
                    Ok(Ok(_)) => None,
                    Ok(Err(error)) => Some(error),
                    Err(error) => Some(error),
                };
                if let Some(error) = error {
                    window::log_failure(
                        app,
                        "tray.open_workspace",
                        format!("failed to open workspace from tray: {error}").as_str(),
                    );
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
            let label = {
                let context = app.state::<WindowContext>();
                let domain_owned = domain.clone();
                context
                    .server
                    .core
                    .call_blocking(move |core| {
                        core.solo_window(&domain_owned).map(|entry| entry.label)
                    })
                    .unwrap_or(None)
            };
            if let Some(label) = label {
                window::close_solo_window(app, &domain, &label);
            }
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
        context
            .server
            .core
            .call_blocking(move |core| {
                let mut domains: Vec<String> = Vec::new();
                for entry in core.solo_windows() {
                    if core
                        .update_solo_window(&entry.domain, |runtime| runtime.visible = visible)
                        .is_some()
                    {
                        domains.push(entry.domain);
                    }
                }
                domains
            })
            .unwrap_or_default()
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
        let domain = domain.to_string();
        if let Err(error) = context.server.core.call_blocking(move |core| {
            core.update_solo_window(&domain, |entry| entry.visible = visible)
        }) {
            crate::state::log_core_call_failure(&context.server, "tray.solo.visible", &error);
        }
    }
    set_solo_window_visible(app, domain, visible);
    refresh_menu(app);
}

// 找到挂件窗口并执行显示/隐藏。
fn set_solo_window_visible(app: &AppHandle, domain: &str, visible: bool) {
    let label = {
        let context = app.state::<WindowContext>();
        let domain = domain.to_string();
        match context
            .server
            .core
            .call_blocking(move |core| core.solo_window(&domain))
            .unwrap_or(None)
        {
            Some(entry) => entry.label,
            None => return,
        }
    };
    if let Some(window) = app.get_webview_window(&label) {
        if visible {
            crate::window::focus_window(&window);
        } else {
            let _ = window.hide();
        }
    }
}

// 关闭所有挂件的鼠标穿透，让用户重新获得点击能力。
fn clear_click_through(app: &AppHandle) {
    let targets: Vec<(String, WorkspaceId)> = {
        let context = app.state::<WindowContext>();
        context
            .server
            .core
            .call_blocking(|core| {
                let mut targets: Vec<(String, WorkspaceId)> = Vec::new();
                for entry in core.solo_windows() {
                    if entry.click_through {
                        core.update_solo_window(&entry.domain, |runtime| {
                            runtime.click_through = false
                        });
                        targets.push((entry.domain, entry.workspace_id));
                    }
                }
                targets
            })
            .unwrap_or_default()
    };
    for (domain, workspace_id) in &targets {
        apply_click_through(app, domain, false);
        window::save_entry_state(app, domain);
        let context = app.state::<WindowContext>();
        let workspace_owned = workspace_id.clone();
        if let Err(error) = context
            .server
            .core
            .call_blocking(move |core| core.notify_plugins_changed(&workspace_owned))
        {
            crate::state::log_core_call_failure(&context.server, "tray.solo.notify", &error);
        }
    }
    refresh_menu(app);
}

// 切换单个挂件的置顶状态并落盘。
fn toggle_always_on_top(app: &AppHandle, domain: &str) {
    let snapshot = {
        let context = app.state::<WindowContext>();
        let domain = domain.to_string();
        context
            .server
            .core
            .call_blocking(move |core| {
                let entry = core.solo_window(&domain)?;
                let next = !entry.always_on_top;
                core.update_solo_window(&domain, |runtime| runtime.always_on_top = next);
                Some((next, entry.workspace_id, entry.label))
            })
            .unwrap_or(None)
    };
    let Some((next, workspace_id, label)) = snapshot else {
        return;
    };
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.set_always_on_top(next);
    }
    window::save_entry_state(app, domain);
    let context = app.state::<WindowContext>();
    if let Err(error) = context
        .server
        .core
        .call_blocking(move |core| core.notify_plugins_changed(&workspace_id))
    {
        crate::state::log_core_call_failure(&context.server, "tray.solo.notify", &error);
    }
    refresh_menu(app);
}

// 切换单个挂件的鼠标穿透状态并落盘。
fn toggle_click_through(app: &AppHandle, domain: &str) {
    let snapshot = {
        let context = app.state::<WindowContext>();
        let domain = domain.to_string();
        context
            .server
            .core
            .call_blocking(move |core| {
                let entry = core.solo_window(&domain)?;
                let next = !entry.click_through;
                core.update_solo_window(&domain, |runtime| runtime.click_through = next);
                Some((next, entry.workspace_id))
            })
            .unwrap_or(None)
    };
    let Some((next, workspace_id)) = snapshot else {
        return;
    };
    apply_click_through(app, domain, next);
    window::save_entry_state(app, domain);
    let context = app.state::<WindowContext>();
    if let Err(error) = context
        .server
        .core
        .call_blocking(move |core| core.notify_plugins_changed(&workspace_id))
    {
        crate::state::log_core_call_failure(&context.server, "tray.solo.notify", &error);
    }
    refresh_menu(app);
}

// 对挂件窗口应用鼠标穿透设置。
fn apply_click_through(app: &AppHandle, domain: &str, enabled: bool) {
    let label = {
        let context = app.state::<WindowContext>();
        let domain = domain.to_string();
        context
            .server
            .core
            .call_blocking(move |core| {
                core.update_solo_window(&domain, |entry| {
                    entry.click_through = enabled;
                    entry.label.clone()
                })
            })
            .unwrap_or(None)
    };
    let Some(label) = label else {
        return;
    };
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.set_ignore_cursor_events(enabled);
    }
}
