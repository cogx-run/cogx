//! 托盘动作执行：工作区/控制中心唤起、挂件显隐、置顶与鼠标穿透切换。

use std::sync::Arc;

use tauri::AppHandle;
use tauri::Manager;

use cogx_core::contract::WorkspaceId;

use crate::window;
use crate::window::WindowContext;

use super::menu::refresh_menu;
use super::model::TrayAction;

/// 执行托盘菜单动作；窗口层操作统一在主线程触发，Core 调用一律异步提交。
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
                open_workspace_async(app, workspace_id);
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
            let label = app
                .try_state::<WindowContext>()
                .and_then(|context| context.solo_windows().label_for_domain(&domain));
            if let Some(label) = label {
                window::close_solo_window(app, &domain, &label);
            }
            refresh_menu(app);
        }
        TrayAction::Quit => app.exit(0),
        TrayAction::Unknown => {}
    }
}

// 异步打开工作区；失败写日志，不阻塞托盘主线程。
fn open_workspace_async(app: &AppHandle, workspace_id: WorkspaceId) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let core = context.server.core.clone();
    let server = Arc::clone(&context.server);
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        match core
            .call(move |core| core.open_workspace(&workspace_id))
            .await
        {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => window::log_failure(
                &app_handle,
                "tray.open_workspace",
                format!("failed to open workspace from tray: {error}").as_str(),
            ),
            Err(error) => {
                crate::state::log_core_call_failure(&server, "tray.open_workspace", &error);
            }
        }
    });
}

// 统一显示或隐藏全部挂件：先更新窗口层缓存与窗口，再异步同步 Core 登记。
fn set_all_visible(app: &AppHandle, visible: bool) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let domains = context.solo_windows().domains();
    for domain in &domains {
        if let Some(cached) = context.solo_windows().get(domain) {
            let mut runtime = cached.runtime.clone();
            runtime.visible = visible;
            context.solo_windows().update_runtime(&runtime);
        }
        set_solo_window_visible(app, domain, visible);
    }
    let domains_owned = domains.clone();
    window::spawn_core_task(app, "tray.solo.visible", move |core| {
        for domain in domains_owned {
            core.update_solo_window(&domain, |entry| entry.visible = visible);
        }
    });
    refresh_menu(app);
}

// 设置单个挂件可见性并异步更新登记。
fn set_solo_visible(app: &AppHandle, domain: &str, visible: bool) {
    if let Some(context) = app.try_state::<WindowContext>()
        && let Some(cached) = context.solo_windows().get(domain)
    {
        let mut runtime = cached.runtime.clone();
        runtime.visible = visible;
        context.solo_windows().update_runtime(&runtime);
    }
    set_solo_window_visible(app, domain, visible);
    let domain_owned = domain.to_string();
    window::spawn_core_task(app, "tray.solo.visible", move |core| {
        core.update_solo_window(&domain_owned, |entry| entry.visible = visible);
    });
    refresh_menu(app);
}

// 找到挂件窗口并执行显示/隐藏；标签直接取窗口层缓存。
fn set_solo_window_visible(app: &AppHandle, domain: &str, visible: bool) {
    let label = app
        .try_state::<WindowContext>()
        .and_then(|context| context.solo_windows().label_for_domain(domain));
    let Some(label) = label else {
        return;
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
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let mut targets: Vec<(String, WorkspaceId)> = Vec::new();
    for domain in context.solo_windows().domains() {
        let Some(cached) = context.solo_windows().get(&domain) else {
            continue;
        };
        if !cached.runtime.click_through {
            continue;
        }
        let mut runtime = cached.runtime.clone();
        runtime.click_through = false;
        let mut state = cached.state.clone();
        state.click_through = false;
        context.solo_windows().update_runtime(&runtime);
        context.solo_windows().update_state(&domain, state, true);
        apply_click_through(app, &domain, false);
        window::save_entry_state(app, &domain);
        targets.push((domain, cached.runtime.workspace_id));
    }
    let targets_owned = targets.clone();
    window::spawn_core_task(app, "tray.solo.click_through", move |core| {
        for (domain, workspace_id) in targets_owned {
            core.update_solo_window(&domain, |entry| entry.click_through = false);
            core.notify_plugins_changed(&workspace_id);
        }
    });
    refresh_menu(app);
}

// 切换单个挂件的置顶状态并落盘。
fn toggle_always_on_top(app: &AppHandle, domain: &str) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let Some(cached) = context.solo_windows().get(domain) else {
        return;
    };
    let next = !cached.runtime.always_on_top;
    let mut runtime = cached.runtime.clone();
    runtime.always_on_top = next;
    let mut state = cached.state.clone();
    state.always_on_top = next;
    context.solo_windows().update_runtime(&runtime);
    context.solo_windows().update_state(domain, state, true);
    if let Some(window) = app.get_webview_window(&runtime.label) {
        let _ = window.set_always_on_top(next);
    }
    window::save_entry_state(app, domain);
    let workspace_id = runtime.workspace_id.clone();
    let domain_owned = domain.to_string();
    window::spawn_core_task(app, "tray.solo.always_on_top", move |core| {
        core.update_solo_window(&domain_owned, |entry| entry.always_on_top = next);
        core.notify_plugins_changed(&workspace_id);
    });
    refresh_menu(app);
}

// 切换单个挂件的鼠标穿透状态并落盘。
fn toggle_click_through(app: &AppHandle, domain: &str) {
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let Some(cached) = context.solo_windows().get(domain) else {
        return;
    };
    let next = !cached.runtime.click_through;
    let mut runtime = cached.runtime.clone();
    runtime.click_through = next;
    let mut state = cached.state.clone();
    state.click_through = next;
    context.solo_windows().update_runtime(&runtime);
    context.solo_windows().update_state(domain, state, true);
    apply_click_through(app, domain, next);
    window::save_entry_state(app, domain);
    let workspace_id = runtime.workspace_id.clone();
    let domain_owned = domain.to_string();
    window::spawn_core_task(app, "tray.solo.click_through", move |core| {
        core.update_solo_window(&domain_owned, |entry| entry.click_through = next);
        core.notify_plugins_changed(&workspace_id);
    });
    refresh_menu(app);
}

// 对挂件窗口应用鼠标穿透设置。
fn apply_click_through(app: &AppHandle, domain: &str, enabled: bool) {
    let label = app
        .try_state::<WindowContext>()
        .and_then(|context| context.solo_windows().label_for_domain(domain));
    let Some(label) = label else {
        return;
    };
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.set_ignore_cursor_events(enabled);
    }
}
