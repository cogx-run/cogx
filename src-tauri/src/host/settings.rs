// 宿主全局设置 API：读取与更新启动偏好。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::StartupMode;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::parse_params;
use crate::state::ServerState;

/// `settings.set` 入参：未提供的字段保持不变。
#[derive(Debug, Deserialize)]
struct SettingsSetParams {
    #[serde(default)]
    startup_mode: Option<String>,
    #[serde(default)]
    batch_startup_enabled: Option<bool>,
}

/// 读取当前全局设置。
pub(super) fn handle_settings_get(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let settings = state.settings.get();
    Ok(json!({ "settings": settings }))
}

/// 更新启动模式或批量拉起开关；写盘成功后返回最新设置。
pub(super) fn handle_settings_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SettingsSetParams = parse_params(params, "settings.set")?;
    let startup_mode = match parsed.startup_mode.as_deref() {
        Some("restore_last_workspace") => Some(StartupMode::RestoreLastWorkspace),
        Some("open_control_center") => Some(StartupMode::OpenControlCenter),
        Some(other) => {
            return Err(
                CogxError::invalid_argument(format!("unsupported startup mode: {other}")).into(),
            );
        }
        None => None,
    };
    let updated = state
        .settings
        .update(startup_mode, parsed.batch_startup_enabled)?;
    state.logger.log_system(
        "info",
        None,
        None,
        "settings.update",
        "UPDATED",
        Some(
            format!(
                "startup_mode={} batch_startup={}",
                startup_mode_text(updated.startup_mode),
                updated.batch_startup_enabled
            )
            .as_str(),
        ),
    );
    Ok(json!({ "settings": updated }))
}

// 启动模式的稳定文本，与契约序列化保持一致。
fn startup_mode_text(mode: StartupMode) -> &'static str {
    match mode {
        StartupMode::RestoreLastWorkspace => "restore_last_workspace",
        StartupMode::OpenControlCenter => "open_control_center",
    }
}
