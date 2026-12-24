//! 宿主 API 分发：按窗口作用域校验后进入方法表，按域分组。
//!
//! 作用域规则在核心层 `cogx_core::HostScope` 维护，这里只做方法分发与错误收口；
//! 宿主错误只带 `code` 与 `message`，不带 `action_url`。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::state::ServerState;

mod backup;
mod cache;
mod data;
mod dialog;
mod dock;
mod logs;
mod params;
mod permission;
mod plugin;
mod preset;
mod settings;
mod source;
mod system;
mod theme;
mod trash;
mod ui;
mod workspace;

/// 分发一条宿主请求：先按窗口令牌作用域校验方法，再进入方法表。
///
/// 同步方法直接返回；导入准备、批量导入与剪贴板导入需要等待阻塞任务，走 await。
pub(crate) async fn dispatch_host(
    state: &Arc<ServerState>,
    identity: &cogx_core::identity::TokenIdentity,
    method: &str,
    params: Value,
) -> anyhow::Result<Value> {
    let scope = match cogx_core::HostScope::from_identity(identity) {
        Some(value) => value,
        None => {
            return Err(CogxError::new(
                ErrorCode::PermissionDenied,
                "token is not bound to a host window",
            )
            .into());
        }
    };
    scope.check_method(identity, method, &params)?;
    let workspace_filter = match &scope {
        cogx_core::HostScope::Workspace(workspace_id) => Some(workspace_id),
        _ => None,
    };
    match method {
        "workspace.list" => workspace::handle_workspace_list(state, workspace_filter),
        "workspace.detail" => workspace::handle_workspace_detail(state, params),
        "workspace.create" => workspace::handle_workspace_create(state, params),
        "workspace.set" => workspace::handle_workspace_set(state, params),
        "workspace.delete" => workspace::handle_workspace_delete(state, params),
        "workspace.open" => workspace::handle_workspace_open(state, params),
        "workspace.close" => workspace::handle_workspace_close(state, params),
        "workspace.move" => workspace::handle_workspace_move(state, params),
        "workspace.relocate" => workspace::handle_workspace_relocate(state, params),
        "workspace.reorder" => workspace::handle_workspace_reorder(state, params),
        "workspace.open_dir" => workspace::handle_workspace_open_dir(state, params),
        "workspace.open_editor" => workspace::handle_workspace_open_editor(state, params),
        "data.report" => data::handle_data_report(state, params).await,
        "data.residuals" => data::handle_data_residuals(state, params),
        "data.cleanup" => data::handle_data_cleanup(state, params).await,
        "data.clear_site_data" => data::handle_data_clear_site_data(state, params).await,
        "system.autostart.get" => system::handle_system_autostart_get(state),
        "system.autostart.set" => system::handle_system_autostart_set(state, params),
        "log.list" => logs::handle_log_list(state, params).await,
        "log.export" => logs::handle_log_export(state, params).await,
        "log.cleanup" => logs::handle_log_cleanup(state, params).await,
        "cache.list" => cache::handle_cache_list(state).await,
        "cache.clean" => cache::handle_cache_clean(state, params).await,
        "settings.get" => settings::handle_settings_get(state),
        "settings.set" => settings::handle_settings_set(state, params),
        "ui.language.get" => ui::handle_ui_language_get(state),
        "ui.language.set" => ui::handle_ui_language_set(state, params),
        "ui.labels.set" => ui::handle_ui_labels_set(state, params),
        "ui.devtools.open" => ui::handle_ui_devtools_open(state, params),
        "theme.list" => theme::handle_theme_list(state, params),
        "theme.detail" => theme::handle_theme_detail(state, params),
        "theme.set" => theme::handle_theme_set(state, params),
        "theme.schedule.get" => theme::handle_theme_schedule_get(state, params),
        "theme.schedule.set" => theme::handle_theme_schedule_set(state, params),
        "theme.clone" => theme::handle_theme_clone(state, params),
        "theme.delete" => theme::handle_theme_delete(state, params),
        "ui.list" => theme::handle_ui_list(state),
        "ui.detail" => theme::handle_ui_detail(state, params),
        "ui.set" => theme::handle_ui_set(state, params),
        "source.mount.list" => source::handle_source_mount_list(state),
        "source.mount.register" => source::handle_source_mount_register(state, params),
        "source.mount.rescan" => source::handle_source_mount_rescan(state, params),
        "source.mount.remove" => source::handle_source_mount_remove(state, params),
        "dialog.notify_ack" => dialog::handle_dialog_notify_ack(state, params),
        "dialog.confirm_respond" => dialog::handle_dialog_confirm_respond(state, params),
        "dialog.fault_resolve" => dialog::handle_dialog_fault_resolve(state, params),
        "dialog.pick_directory" => dialog::handle_dialog_pick_directory(state, params).await,
        "dialog.native_alert" => dialog::handle_dialog_native_alert(state, params).await,
        "dialog.permission_open_center" => {
            dialog::handle_dialog_permission_open_center(state, identity, params)
        }
        "dialog.auth_dismiss" => dialog::handle_dialog_auth_dismiss(state, identity, params),
        "plugin.list" => plugin::handle_plugin_list(state, params),
        "plugin.detail" => plugin::handle_plugin_detail(state, params),
        "plugin.set" => plugin::handle_plugin_set(state, params),
        "plugin.config.get" => plugin::handle_plugin_get_config(state, params),
        "plugin.config.set" => plugin::handle_plugin_set_config(state, params),
        "plugin.open" => plugin::handle_plugin_open(state, params),
        "plugin.close" => plugin::handle_plugin_close(state, params),
        "plugin.delete" => plugin::handle_plugin_delete(state, params),
        "plugin.clone" => plugin::handle_plugin_clone(state, params),
        "plugin.open_source_dir" => plugin::handle_plugin_open_source_dir(state, params),
        "plugin.runtime.list" => plugin::runtime::handle_plugin_runtime_list(state, params),
        "plugin.runtime.window.set" => {
            plugin::runtime::handle_plugin_runtime_window_set(state, params)
        }
        "plugin.runtime.window.switch_mode" => {
            plugin::runtime::handle_plugin_runtime_window_switch_mode(state, params)
        }
        "plugin.runtime.window.center" => {
            plugin::runtime::handle_plugin_runtime_window_center(state, params)
        }
        "plugin.runtime.window.devtools" => {
            plugin::runtime::handle_plugin_runtime_window_devtools(state, params)
        }
        "plugin.import.prepare" => {
            plugin::import::handle_plugin_prepare_staging(state, params).await
        }
        "plugin.import.commit" => plugin::import::handle_plugin_import_staging(state, params).await,
        "plugin.import.clipboard" => {
            plugin::import::handle_plugin_import_clipboard(state, params).await
        }
        "backup.list" => backup::handle_backup_list(state, params),
        "backup.restore" => backup::handle_backup_restore(state, params),
        "backup.cleanup" => backup::handle_backup_cleanup(state, params),
        "preset.list" => preset::handle_preset_list(state, params),
        "preset.detail" => preset::handle_preset_detail(state, params),
        "preset.set" => preset::handle_preset_set(state, params),
        "preset.delete" => preset::handle_preset_delete(state, params),
        "preset.open" => preset::handle_preset_open(state, params),
        "preset.reopen_slot" => preset::handle_preset_reopen_slot(state, params).await,
        "dock.get" => dock::handle_dock_get(state, params),
        "dock.set" => dock::handle_dock_set(state, params),
        "permission.list" => permission::handle_permission_list(state, params),
        "permission.detail" => permission::handle_permission_detail(state, params),
        "permission.list_dirs" => permission::handle_permission_list_dirs(state, params),
        "permission.set" => permission::handle_permission_set(state, params),
        "trash.list" => trash::handle_trash_list(state, params),
        "trash.soft_delete" => trash::handle_trash_soft_delete(state, params),
        "trash.restore" => trash::handle_trash_restore(state, params),
        "trash.purge" => trash::handle_trash_purge(state, params),
        "trash.empty" => trash::handle_trash_empty(state, params),
        other => Err(CogxError::new(
            ErrorCode::NotSupported,
            format!("method not supported: {other}"),
        )
        .into()),
    }
}

/// 解析宿主方法入参：统一把 serde 错误转换成 `INVALID_ARGUMENT` 并带上方法名。
pub(super) fn parse_params<T>(params: Value, method: &str) -> anyhow::Result<T>
where
    T: DeserializeOwned,
{
    serde_json::from_value(params).map_err(|error| {
        CogxError::invalid_argument(format!("invalid {method} params: {error}")).into()
    })
}
