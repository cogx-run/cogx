// 宿主快捷键 API：读取、保存与重置快捷键绑定，并在保存后同步系统热键、广播变更。

use std::sync::Arc;

use cogx_core::contract::ShortcutUpdateParams;
use serde_json::Value;

use super::result_value;
use crate::state::ServerState;

/// `shortcut.list`：读取当前绑定、可绑定事件目录与运行时冲突状态。
pub(super) async fn handle_shortcut_list(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let mut result = state.core.call(|core| core.shortcut_list()).await?;
    result.conflicts = state.shortcut_conflicts();
    result_value(result)
}

/// `shortcut.update`：校验并保存一组或两组绑定；写盘后同步系统热键并推送变更。
pub(super) async fn handle_shortcut_update(
    state: &Arc<ServerState>,
    parsed: ShortcutUpdateParams,
) -> anyhow::Result<Value> {
    let global_rows = parsed.global.as_ref().map(Vec::len);
    let in_app_rows = parsed.in_app.as_ref().map(Vec::len);
    let mut result = state
        .core
        .call(move |core| core.shortcut_update(parsed))
        .await??;
    if let Some(app) = &state.app_handle {
        crate::shortcut::sync_global_shortcuts(app);
    }
    result.conflicts = state.shortcut_conflicts();
    state.logger().log_system(
        "info",
        None,
        None,
        "shortcut.update",
        "SAVED",
        Some(
            format!(
                "global={} in_app={}",
                global_rows
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "-".to_string()),
                in_app_rows
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "-".to_string())
            )
            .as_str(),
        ),
    );
    crate::shortcut::broadcast_shortcut_changed(state);
    result_value(result)
}

/// `shortcut.reset`：恢复默认绑定；同步系统热键并推送变更。
pub(super) async fn handle_shortcut_reset(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let mut result = state.core.call(|core| core.shortcut_reset()).await??;
    if let Some(app) = &state.app_handle {
        crate::shortcut::sync_global_shortcuts(app);
    }
    result.conflicts = state.shortcut_conflicts();
    state
        .logger()
        .log_system("info", None, None, "shortcut.reset", "RESET", None);
    crate::shortcut::broadcast_shortcut_changed(state);
    result_value(result)
}
