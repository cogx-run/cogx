//! 宿主 API 分发：按窗口作用域校验后进入方法表，按资源分组。
//!
//! 作用域规则在核心层 `cogx_core::HostScope` 维护，这里只做方法分发与错误收口；
//! 宿主错误只带 `code` 与 `message`，不带 `action_url`。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::HostError;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::state::ServerState;

mod auth;
mod backup;
mod cache;
mod data;
mod dock;
mod fault;
mod language;
mod logs;
mod notify;
mod params;
mod permission;
mod plugin;
mod preset;
mod running;
mod settings;
mod source;
mod system;
mod trash;
mod window;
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
        "workspace.register" => workspace::handle_workspace_register(state, params),
        "workspace.open" => workspace::handle_workspace_open(state, params),
        "workspace.close" => workspace::handle_workspace_close(state, params),
        "workspace.set_open_on_startup" => {
            workspace::handle_workspace_set_open_on_startup(state, params)
        }
        "workspace.rename" => workspace::handle_workspace_rename(state, params),
        "workspace.unregister" => workspace::handle_workspace_unregister(state, params),
        "workspace.move" => workspace::handle_workspace_move(state, params),
        "workspace.relocate" => workspace::handle_workspace_relocate(state, params),
        "workspace.reorder" => workspace::handle_workspace_reorder(state, params),
        "workspace.open_dir" => workspace::handle_workspace_open_dir(state, params),
        "workspace.update_preferences" => {
            workspace::handle_workspace_update_preferences(state, params)
        }
        "workspace.open_editor" => workspace::handle_workspace_open_editor(state, params),
        "system.proxy_get" => system::handle_system_proxy_get(state),
        "system.proxy_set" => system::handle_system_proxy_set(state, params),
        "system.autostart_get" => system::handle_system_autostart_get(state),
        "system.autostart_set" => system::handle_system_autostart_set(state, params),
        "workspace.data_report" => data::handle_workspace_data_report(state, params).await,
        "workspace.residual_list" => data::handle_workspace_residual_list(state, params),
        "workspace.reset_config" => data::handle_workspace_reset_config(state, params),
        "workspace.delete_storage" => data::handle_workspace_delete_storage(state, params),
        "workspace.clear_auth" => data::handle_workspace_clear_auth(state, params),
        "workspace.residual_cleanup_all" => {
            data::handle_workspace_residual_cleanup_all(state, params).await
        }
        "log.query" => logs::handle_log_query(state, params).await,
        "log.export" => logs::handle_log_export(state, params).await,
        "log.cleanup" => logs::handle_log_cleanup(state, params).await,
        "cache.list" => cache::handle_cache_list(state).await,
        "cache.clean" => cache::handle_cache_clean(state, params).await,
        "settings.get" => settings::handle_settings_get(state),
        "settings.set" => settings::handle_settings_set(state, params),
        "language.get" => language::handle_language_get(state),
        "language.set" => language::handle_language_set(state, params),
        "ui.set_labels" => language::handle_ui_set_labels(state, params),
        "source.mount_list" => source::handle_source_mount_list(state),
        "source.mount_register" => source::handle_source_mount_register(state, params),
        "source.mount_rescan" => source::handle_source_mount_rescan(state, params),
        "source.mount_remove" => source::handle_source_mount_remove(state, params),
        "notify.click" => notify::handle_notify_click(state, params),
        "notify.dismiss" => notify::handle_notify_dismiss(state, params),
        "confirm.respond" => notify::handle_confirm_respond(state, params),
        "fault.resolve" => fault::handle_fault_resolve(state, params),
        "internal.open_devtools" => window::handle_internal_open_devtools(state, params),
        "dialog.pick_directory" => window::handle_dialog_pick_directory(state, params).await,
        "dialog.native_alert" => window::handle_dialog_native_alert(state, params).await,
        "plugin.list" => plugin::handle_plugin_list(state, params),
        "plugin.set_favorite" => plugin::handle_plugin_set_favorite(state, params),
        "plugin.set_enabled" => plugin::handle_plugin_set_enabled(state, params),
        "plugin.set_auto_reload" => plugin::handle_plugin_set_auto_reload(state, params),
        "plugin.set_navbar" => plugin::handle_plugin_set_navbar(state, params),
        "plugin.open" => plugin::handle_plugin_open(state, params),
        "plugin.close" => plugin::handle_plugin_close(state, params),
        "plugin.clone" => plugin::handle_plugin_clone(state, params),
        "plugin.set_open_with_workspace" => {
            plugin::handle_plugin_set_open_with_workspace(state, params)
        }
        "plugin.set_default_mode" => plugin::handle_plugin_set_default_mode(state, params),
        "plugin.get_config" => plugin::handle_plugin_get_config(state, params),
        "plugin.set_config" => plugin::handle_plugin_set_config(state, params),
        "plugin.get_readme" => plugin::handle_plugin_get_readme(state, params),
        "plugin.delete" => plugin::handle_plugin_delete(state, params),
        "plugin.open_source_dir" => plugin::handle_plugin_open_source_dir(state, params),
        "backup.list" => backup::handle_backup_list(state, params),
        "backup.restore" => backup::handle_backup_restore(state, params),
        "backup.cleanup" => backup::handle_backup_cleanup(state, params),
        "plugin.clear_site_data" => data::handle_plugin_clear_site_data(state, params).await,
        "plugin.running_list" => running::handle_plugin_running_list(state, params),
        "plugin.set_window_appearance" => {
            running::handle_plugin_set_window_appearance(state, params)
        }
        "plugin.switch_mode" => running::handle_plugin_switch_mode(state, params),
        "plugin.center_window" => running::handle_plugin_center_window(state, params),
        "plugin.set_window_devtools" => running::handle_plugin_set_window_devtools(state, params),
        "plugin.prepare_staging" => {
            plugin::import::handle_plugin_prepare_staging(state, params).await
        }
        "plugin.import_staging" => {
            plugin::import::handle_plugin_import_staging(state, params).await
        }
        "plugin.import_clipboard" => {
            plugin::import::handle_plugin_import_clipboard(state, params).await
        }
        "preset.list" => preset::handle_preset_list(state, params),
        "preset.save" => preset::handle_preset_save(state, params),
        "preset.delete" => preset::handle_preset_delete(state, params),
        "preset.open" => preset::handle_preset_open(state, params),
        "preset.reopen_slot" => preset::handle_preset_reopen_slot(state, params).await,
        "dock.get" => dock::handle_dock_get(state, params),
        "dock.save" => dock::handle_dock_save(state, params),
        "auth.dismiss" => auth::handle_auth_dismiss(state, identity, params),
        "permission.open_center" => auth::handle_permission_open_center(state, identity, params),
        "permission.get" => permission::handle_permission_get(state, params),
        "permission.list_dirs" => permission::handle_permission_list_dirs(state, params),
        "permission.set_network" => permission::handle_permission_set_network(state, params),
        "permission.set_workspace" => permission::handle_permission_set_workspace(state, params),
        "permission.set_quota" => permission::handle_permission_set_quota(state, params),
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

/// 把任意内部错误收口成宿主错误结构，未知错误归 INTERNAL。
pub(crate) fn host_error_from(error: anyhow::Error) -> HostError {
    match error.downcast::<CogxError>() {
        Ok(cogx) => HostError::new(cogx.code, cogx.message),
        Err(other) => HostError::new(ErrorCode::Internal, other.to_string()),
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
