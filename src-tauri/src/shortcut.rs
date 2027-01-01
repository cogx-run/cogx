//! 全局快捷键运行时：把 Core 中的全局绑定注册为系统热键、记录冲突状态并在触发时分发。
//!
//! 所有系统调用都经 `tauri-plugin-global-shortcut`（平台能力封装）完成；
//! Core 只存绑定与事件目录，触发后宿主动作由窗口层执行、插件事件经 Core 推给运行实例。

use std::str::FromStr;
use std::sync::Arc;
use std::sync::Mutex;

use cogx_core::contract::SHORTCUT_ACTION_CONTROL_OPEN;
use cogx_core::contract::SHORTCUT_ACTION_WORKSHOP_OPEN;
use cogx_core::contract::SHORTCUT_PLUGIN_EVENT_PREFIX;
use cogx_core::contract::ShortcutConflictView;
use tauri::AppHandle;
use tauri::Manager;
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use tauri_plugin_global_shortcut::Shortcut;
use tauri_plugin_global_shortcut::ShortcutEvent;
use tauri_plugin_global_shortcut::ShortcutState;

use crate::state::ServerState;
use crate::window;
use crate::window::WindowContext;

// 同步流程串行锁：启动与多次保存可能并发触发，避免注销与注册交错。
static SYNC_LOCK: Mutex<()> = Mutex::new(());

/// 启动或保存绑定后同步系统热键：先注销全部已注册项，再注册当前启用的全局行。
///
/// 返回注册失败的冲突列表（被其它软件占用或平台不支持）；单个失败不影响其它行。
pub fn sync_global_shortcuts(app: &AppHandle) -> Vec<ShortcutConflictView> {
    let Some(context) = app.try_state::<WindowContext>() else {
        return Vec::new();
    };
    let _guard = cogx_core::lock_recover(&SYNC_LOCK);
    let bindings = match context
        .server
        .core
        .call_blocking(|core| core.shortcut_global_bindings())
    {
        Ok(value) => value,
        Err(error) => {
            crate::state::log_core_call_failure(&context.server, "shortcut.sync", &error);
            return Vec::new();
        }
    };
    let shortcuts = app.global_shortcut();
    if let Err(error) = shortcuts.unregister_all() {
        context.server.logger().log_system(
            "warn",
            None,
            None,
            "shortcut.sync",
            "UNREGISTER_FAILED",
            Some(error.to_string().as_str()),
        );
    }
    let mut registered: Vec<(u32, Vec<String>)> = Vec::new();
    let mut conflicts: Vec<ShortcutConflictView> = Vec::new();
    for binding in bindings {
        let Some(shortcut) = parse_shortcut(&binding.accelerator) else {
            conflicts.push(ShortcutConflictView {
                accelerator: binding.accelerator.clone(),
                reason: "unsupported".to_string(),
            });
            continue;
        };
        match shortcuts.register(shortcut) {
            Ok(()) => registered.push((shortcut.id(), binding.events.clone())),
            Err(_) => conflicts.push(ShortcutConflictView {
                accelerator: binding.accelerator.clone(),
                reason: "occupied".to_string(),
            }),
        }
    }
    context.set_global_shortcuts(registered);
    context.server.set_shortcut_conflicts(conflicts.clone());
    for conflict in &conflicts {
        context.server.logger().log_system(
            "warn",
            None,
            None,
            "shortcut.register",
            "CONFLICT",
            Some(
                format!(
                    "accelerator={} reason={}",
                    conflict.accelerator, conflict.reason
                )
                .as_str(),
            ),
        );
    }
    conflicts
}

/// 系统热键回调：只处理按下事件，按注册时记录的事件列表依次执行。
pub fn handle_global_shortcut(app: &AppHandle, _shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }
    let Some(context) = app.try_state::<WindowContext>() else {
        return;
    };
    let events = context.global_shortcut_events(event.id());
    if events.is_empty() {
        return;
    }
    for action in events {
        execute_action(app, &context, &action);
    }
}

// 执行单个快捷键事件：宿主动作同步触发窗口请求，插件事件异步推给 Core 分发。
fn execute_action(app: &AppHandle, context: &WindowContext, action: &str) {
    let state = Arc::clone(&context.server);
    if action == SHORTCUT_ACTION_CONTROL_OPEN {
        if let Err(error) = window::ensure_control_window(app, context.port) {
            log_trigger_failure(&state, action, &error.to_string());
            return;
        }
        log_trigger_ok(&state, action, "window=control");
        return;
    }
    if action == SHORTCUT_ACTION_WORKSHOP_OPEN {
        tauri::async_runtime::spawn(async move {
            match crate::host::window::open_workshop(&state).await {
                Ok(_) => {
                    log_trigger_ok(&state, SHORTCUT_ACTION_WORKSHOP_OPEN, "panel=workshop-home")
                }
                Err(error) => {
                    log_trigger_failure(&state, SHORTCUT_ACTION_WORKSHOP_OPEN, &error.to_string())
                }
            }
        });
        return;
    }
    if action.starts_with(SHORTCUT_PLUGIN_EVENT_PREFIX) {
        let action_owned = action.to_string();
        let core = state.core.clone();
        tauri::async_runtime::spawn(async move {
            let lookup = action_owned.clone();
            match core
                .call(move |core| core.trigger_plugin_shortcut(&lookup))
                .await
            {
                Ok(Ok(delivered)) => {
                    log_trigger_ok(&state, &action_owned, &format!("instances={delivered}"))
                }
                Ok(Err(error)) => log_trigger_failure(&state, &action_owned, &error.to_string()),
                Err(error) => {
                    crate::state::log_core_call_failure(&state, "shortcut.trigger", &error);
                }
            }
        });
        return;
    }
    log_trigger_failure(&state, action, "unknown shortcut event");
}

// 把规范组合键转换为平台热键：`Mod` 映射为平台主修饰键（macOS Command、其它 Control）。
pub fn parse_shortcut(accelerator: &str) -> Option<Shortcut> {
    let mut tokens: Vec<String> = Vec::new();
    for token in accelerator.split('+') {
        let mapped = match token {
            "Mod" => "CommandOrControl",
            "Ctrl" => "Control",
            "Alt" => "Alt",
            "Shift" => "Shift",
            other => other,
        };
        tokens.push(mapped.to_string());
    }
    Shortcut::from_str(&tokens.join("+")).ok()
}

// 触发成功的系统日志。
fn log_trigger_ok(state: &ServerState, action: &str, detail: &str) {
    state.logger().log_system(
        "info",
        None,
        None,
        "shortcut.trigger",
        "OK",
        Some(format!("action={action} {detail}").as_str()),
    );
}

// 触发失败的系统日志。
fn log_trigger_failure(state: &ServerState, action: &str, detail: &str) {
    state.logger().log_system(
        "error",
        None,
        None,
        "shortcut.trigger",
        "FAILED",
        Some(format!("action={action} detail={detail}").as_str()),
    );
}

/// 异步广播 `shortcut.changed`：在 Core 线程读最新绑定并附带当前冲突状态推给全部宿主窗口。
pub fn broadcast_shortcut_changed(state: &Arc<ServerState>) {
    let server = Arc::clone(state);
    let core = server.core.clone();
    let conflicts = server.shortcut_conflicts();
    tauri::async_runtime::spawn(async move {
        let result = core
            .call(move |core| core.shortcut_broadcast(conflicts))
            .await;
        if let Err(error) = result {
            crate::state::log_core_call_failure(&server, "shortcut.broadcast", &error);
        }
    });
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::parse_shortcut;

    // 覆盖：规范组合键可转换为平台热键，Mod 映射为 CommandOrControl，非法键返回 None。
    #[test]
    fn parses_canonical_accelerators() {
        let parsed = parse_shortcut("Ctrl+Alt+T").expect("shortcut should parse");
        assert_eq!(parsed.key, tauri_plugin_global_shortcut::Code::KeyT);
        assert!(parse_shortcut("Mod+Shift+E").is_some());
        assert!(parse_shortcut("Ctrl+NotAKey").is_none());
    }
}
