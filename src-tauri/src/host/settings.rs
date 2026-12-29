// 宿主全局设置 API：读取与更新启动偏好、退出偏好、网络代理、界面语言与侧栏宽度。

use std::sync::Arc;

use cogx_core::contract::ExitMode;
use cogx_core::contract::SettingsResult;
use cogx_core::contract::SettingsUpdateParams;
use cogx_core::contract::StartupMode;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 读取当前全局设置。
pub(super) async fn handle_settings_get(state: &Arc<ServerState>) -> anyhow::Result<Value> {
    let settings = state.core.call(|core| core.settings().get()).await?;
    result_value(SettingsResult { settings })
}

/// 更新全局设置字段；写盘成功后返回最新设置，语言变化时同步刷新托盘与窗口。
pub(super) async fn handle_settings_update(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: SettingsUpdateParams = parse_params(params, "settings.update")?;
    let startup_mode = parsed.startup_mode;
    let exit_mode = parsed.exit_mode;
    let network_proxy = parsed.network_proxy;
    let developer_mode = parsed.developer_mode;
    let language = parsed.language;
    let language_changed = language.is_some();
    let control_sidebar_width = parsed.control_sidebar_width;
    let workspace_sidebar_width = parsed.workspace_sidebar_width;
    let updated = state
        .core
        .call(move |core| -> anyhow::Result<cogx_core::GlobalSettings> {
            let updated = core
                .settings()
                .update(cogx_core::settings::SettingsUpdate {
                    startup_mode,
                    exit_mode,
                    network_proxy,
                    developer_mode,
                    control_sidebar_width,
                    workspace_sidebar_width,
                })?;
            if let Some(language) = language {
                core.set_language(language)?;
                return Ok(core.settings().get());
            }
            Ok(updated)
        })
        .await??;
    if language_changed && let Some(app) = &state.app_handle {
        crate::tray::refresh_menu(app);
        crate::window::apply_language(app);
    }
    // 开发者模式变化即时通知已打开的宿主窗口与运行中的插件页面。
    if let Some(enabled) = developer_mode {
        state
            .core
            .call(move |core| -> anyhow::Result<()> {
                core.broadcast_host_event(
                    cogx_core::contract::HOST_EVENT_DEVELOPER_MODE_CHANGED,
                    serde_json::json!({ "enabled": enabled }),
                );
                crate::server::injection::push_developer_mode_change(core, enabled);
                Ok(())
            })
            .await??;
    }
    state.logger().log_system(
        "info",
        None,
        None,
        "settings.update",
        "UPDATED",
        Some(
            format!(
                "startup_mode={} exit_mode={} proxy={} developer_mode={}",
                startup_mode_text(updated.startup_mode),
                exit_mode_text(updated.exit_mode),
                if updated.network_proxy.is_some() {
                    "set"
                } else {
                    "none"
                },
                updated.developer_mode
            )
            .as_str(),
        ),
    );
    result_value(SettingsResult { settings: updated })
}

// 启动模式的稳定文本，与契约序列化保持一致。
fn startup_mode_text(mode: StartupMode) -> &'static str {
    match mode {
        StartupMode::RestoreLastWorkspace => "restore_last_workspace",
        StartupMode::OpenControlCenter => "open_control_center",
    }
}

// 退出偏好的稳定文本，与契约序列化保持一致。
fn exit_mode_text(mode: ExitMode) -> &'static str {
    match mode {
        ExitMode::KeepInTray => "keep_in_tray",
        ExitMode::QuitOnLastWindow => "quit_on_last_window",
    }
}
