//! 宿主 API 分发：校验宿主窗口令牌与方法名后进入方法表，按域分组。
//!
//! 宿主 UI 窗口共用同一套方法权限，核心层只维护方法名总表，这里做身份校验、方法分发与错误收口；
//! 宿主错误只带 `code` 与 `message`，不带 `action_url`。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::is_host_method;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::state::ServerState;

mod backup;
mod cache;
mod data;
mod dialog;
mod dock;
mod helper;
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
mod wallpaper;
mod window;
mod workspace;
mod workspace_files;

/// 分发一条宿主请求：先校验宿主窗口令牌与方法名，再进入方法表。
///
/// 同步方法直接返回；导入准备与本地路径导入需要等待阻塞任务，走 await。
pub(crate) async fn dispatch_host(
    state: &Arc<ServerState>,
    identity: &cogx_core::identity::TokenIdentity,
    method: &str,
    params: Value,
) -> anyhow::Result<Value> {
    if !identity.is_host_window() {
        return Err(CogxError::new(
            ErrorCode::PermissionDenied,
            "token is not bound to a host window",
        )
        .into());
    }
    if !is_host_method(method) {
        return Err(CogxError::new(
            ErrorCode::NotSupported,
            format!("method is not supported: {method}"),
        )
        .into());
    }
    dispatch_host_method(state, identity, method, params).await
}

// 宿主方法分发表：每个方法在这里登记一次名称与处理器，分发与注册表比对都基于同一份名单。
macro_rules! host_methods {
    (($state:ident, $identity:ident, $method:ident, $params:ident) => { $( $name:literal => $handler:expr ),* $(,)? }) => {
        /// 分发层实际登记的方法名，供一致性测试与注册表比对。
        #[cfg(test)]
        pub(super) const DISPATCHED_HOST_METHODS: &[&str] = &[ $( $name ),* ];

        async fn dispatch_host_method(
            $state: &Arc<ServerState>,
            $identity: &cogx_core::identity::TokenIdentity,
            $method: &str,
            $params: Value,
        ) -> anyhow::Result<Value> {
            match $method {
                $( $name => $handler.await, )*
                other => Err(CogxError::new(
                    ErrorCode::NotSupported,
                    format!("method not supported: {other}"),
                )
                .into()),
            }
        }
    };
}

host_methods! {
    (state, identity, method, params) => {
    "workspace.list" => workspace::handle_workspace_list(state, params),
    "workspace.detail" => workspace::handle_workspace_detail(state, params),
    "workspace.check_path" => workspace::handle_workspace_check_path(state, params),
    "workspace.create" => workspace::handle_workspace_create(state, params),
    "workspace.set" => workspace::handle_workspace_set(state, params),
    "workspace.delete" => workspace::handle_workspace_delete(state, params),
    "workspace.open" => workspace::handle_workspace_open(state, params),
    "workspace.close" => workspace::handle_workspace_close(state, params),
    "workspace.move" => workspace::handle_workspace_move(state, params),
    "workspace.relocate" => workspace::handle_workspace_relocate(state, params),
    "workspace.reorder" => workspace::handle_workspace_reorder(state, params),
    "workspace.open_dir" => workspace::handle_workspace_open_dir(state, params),
    "workspace.files.list" => workspace_files::handle_workspace_files_list(state, identity, params),
    "workspace.files.read" => workspace_files::handle_workspace_files_read(state, identity, params),
    "workspace.files.search" => {
        workspace_files::handle_workspace_files_search(state, identity, params)
    },
    "workspace.files.open" => workspace_files::handle_workspace_files_open(state, identity, params),
    "workspace.tabs.list" => workspace_files::handle_workspace_tabs_list(state, params),
    "workspace.tabs.activate" => workspace_files::handle_workspace_tabs_activate(state, params),
    "workspace.tabs.close" => workspace_files::handle_workspace_tabs_close(state, params),
    "workspace.tabs.close_all" => {
        workspace_files::handle_workspace_tabs_close_all(state, params)
    },
    "workspace.tabs.reorder" => workspace_files::handle_workspace_tabs_reorder(state, params),
    "data.report" => data::handle_data_report(state, params),
    "data.residuals" => data::handle_data_residuals(state, params),
    "data.cleanup" => data::handle_data_cleanup(state, params),
    "data.clear_site_data" => data::handle_data_clear_site_data(state, params),
    "system.autostart.get" => system::handle_system_autostart_get(state),
    "system.autostart.set" => system::handle_system_autostart_set(state, params),
    "log.list" => logs::handle_log_list(state, params),
    "log.filters" => logs::handle_log_filters(state),
    "log.export" => logs::handle_log_export(state, params),
    "log.open_dir" => logs::handle_log_open_dir(state),
    "log.open_export_dir" => logs::handle_log_open_export_dir(state),
    "log.cleanup" => logs::handle_log_cleanup(state, params),
    "cache.list" => cache::handle_cache_list(state, params),
    "cache.clean" => cache::handle_cache_clean(state, params),
    "settings.get" => settings::handle_settings_get(state),
    "settings.set" => settings::handle_settings_set(state, params),
    "ui.language.get" => ui::handle_ui_language_get(state),
    "ui.language.set" => ui::handle_ui_language_set(state, params),
    "ui.devtools.open" => ui::handle_ui_devtools_open(state, identity, params),
    "window.minimize" => window::handle_window_minimize(state, identity, params),
    "window.toggle_maximize" => window::handle_window_toggle_maximize(state, identity, params),
    "window.close" => window::handle_window_close(state, identity, params),
    "window.start_dragging" => window::handle_window_start_dragging(state, identity, params),
    "window.start_resize_dragging" => {
        window::handle_window_start_resize_dragging(state, identity, params)
    },
    "window.set_always_on_top" => {
        window::handle_window_set_always_on_top(state, identity, params)
    },
    "window.state" => window::handle_window_state(state, identity, params),
    "window.open_control_settings" => window::handle_window_open_control_settings(state, params),
    "theme.list" => theme::handle_theme_list(state, params),
    "theme.detail" => theme::handle_theme_detail(state, params),
    "theme.set" => theme::handle_theme_set(state, params),
    "theme.schedule.set" => theme::handle_theme_schedule_set(state, params),
    "theme.clone" => theme::handle_theme_clone(state, params),
    "theme.delete" => theme::handle_theme_delete(state, params),
    "theme.context.set" => theme::handle_theme_context_set(state, identity, params),
    "ui.list" => theme::handle_ui_list(state, params),
    "ui.detail" => theme::handle_ui_detail(state, params),
    "ui.set" => theme::handle_ui_set(state, params),
    "source.mount.list" => source::handle_source_mount_list(state, params),
    "source.mount.register" => source::handle_source_mount_register(state, params),
    "source.mount.rescan" => source::handle_source_mount_rescan(state, params),
    "source.mount.rename" => source::handle_source_mount_rename(state, params),
    "source.mount.open_dir" => source::handle_source_mount_open_dir(state, params),
    "source.mount.remove" => source::handle_source_mount_remove(state, params),
    "helper.docs" => helper::handle_helper_docs(state),
    "helper.copy" => helper::handle_helper_copy(state),
    "dialog.notify_ack" => dialog::handle_dialog_notify_ack(state, params),
    "dialog.confirm_respond" => dialog::handle_dialog_confirm_respond(state, params),
    "dialog.fault_resolve" => dialog::handle_dialog_fault_resolve(state, params),
    "dialog.pick_directory" => dialog::handle_dialog_pick_directory(state, params),
    "dialog.pick_files" => dialog::handle_dialog_pick_files(state, params),
    "dialog.native_alert" => dialog::handle_dialog_native_alert(state, params),
    "dialog.permission_open_center" => {
        dialog::handle_dialog_permission_open_center(state, identity, params)
    },
    "dialog.auth_dismiss" => dialog::handle_dialog_auth_dismiss(state, identity, params),
    "plugin.list" => plugin::handle_plugin_list(state, params),
    "plugin.detail" => plugin::handle_plugin_detail(state, params),
    "plugin.set" => plugin::handle_plugin_set(state, params),
    "plugin.config.get" => plugin::handle_plugin_get_config(state, params),
    "plugin.config.set" => plugin::handle_plugin_set_config(state, params),
    "plugin.open" => plugin::handle_plugin_open(state, params),
    "plugin.close" => plugin::handle_plugin_close(state, params),
    "plugin.restart" => plugin::handle_plugin_restart(state, params),
    "plugin.delete" => plugin::handle_plugin_delete(state, params),
    "plugin.clone" => plugin::handle_plugin_clone(state, params),
    "plugin.open_source_dir" => plugin::handle_plugin_open_source_dir(state, params),
    "plugin.appearance.get" => plugin::runtime::handle_plugin_appearance_get(state, params),
    "plugin.appearance.set" => plugin::runtime::handle_plugin_appearance_set(state, params),
    "plugin.runtime.list" => plugin::runtime::handle_plugin_runtime_list(state, params),
    "plugin.runtime.window.set" => {
        plugin::runtime::handle_plugin_runtime_window_set(state, params)
    },
    "plugin.runtime.window.switch_mode" => {
        plugin::runtime::handle_plugin_runtime_window_switch_mode(state, params)
    },
    "plugin.runtime.window.center" => {
        plugin::runtime::handle_plugin_runtime_window_center(state, params)
    },
    "plugin.runtime.window.devtools" => {
        plugin::runtime::handle_plugin_runtime_window_devtools(state, params)
    },
    "plugin.import.prepare" => {
        plugin::import::handle_plugin_prepare_staging(state, params)
    },
    "plugin.import.commit" => plugin::import::handle_plugin_import_staging(state, params),
    "plugin.import.from_paths" => {
        plugin::import::handle_plugin_import_from_paths(state, params)
    },
    "plugin.import.clipboard" => plugin::import::handle_plugin_import_clipboard(state),
    "backup.list" => backup::handle_backup_list(state, params),
    "backup.restore" => backup::handle_backup_restore(state, params),
    "backup.cleanup" => backup::handle_backup_cleanup(state, params),
    "preset.list" => preset::handle_preset_list(state, params),
    "preset.detail" => preset::handle_preset_detail(state, params),
    "preset.set" => preset::handle_preset_set(state, params),
    "preset.delete" => preset::handle_preset_delete(state, params),
    "preset.open" => preset::handle_preset_open(state, params),
    "preset.run_mode" => preset::handle_preset_run_mode(state, params),
    "preset.close" => preset::handle_preset_close(state, params),
    "preset.reopen_slot" => preset::handle_preset_reopen_slot(state, params),
    "dock.get" => dock::handle_dock_get(state, params),
    "dock.set" => dock::handle_dock_set(state, params),
    "wallpaper.list" => wallpaper::handle_wallpaper_list(state, params),
    "wallpaper.set" => wallpaper::handle_wallpaper_set(state, params),
    "wallpaper.start" => wallpaper::handle_wallpaper_start(state, params),
    "wallpaper.stop" => wallpaper::handle_wallpaper_stop(state, params),
    "wallpaper.start_target" => wallpaper::handle_wallpaper_start_target(state, params),
    "permission.list" => permission::handle_permission_list(state, params),
    "permission.detail" => permission::handle_permission_detail(state, params),
    "permission.list_dirs" => permission::handle_permission_list_dirs(state, params),
    "permission.list_entries" => permission::handle_permission_list_entries(state, params),
    "permission.open_dialog" => permission::handle_permission_open_dialog(state, params),
    "permission.set" => permission::handle_permission_set(state, params),
    "trash.list" => trash::handle_trash_list(state, params),
    "trash.soft_delete" => trash::handle_trash_soft_delete(state, params),
    "trash.restore" => trash::handle_trash_restore(state, params),
    "trash.purge" => trash::handle_trash_purge(state, params),
    "trash.empty" => trash::handle_trash_empty(state, params),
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

/// 把宿主响应契约结构序列化成 JSON，保证响应字段与生成的 TS 结果类型同源。
pub(crate) fn result_value<T: serde::Serialize>(value: T) -> anyhow::Result<Value> {
    Ok(serde_json::to_value(value)?)
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::DISPATCHED_HOST_METHODS;
    use cogx_core::contract::HOST_METHODS;

    // 覆盖：分发层登记的方法名与注册表完全一致，新增或删除方法时两边不会漏改。
    #[test]
    fn dispatch_list_matches_registry() {
        let mut registry: Vec<&str> = HOST_METHODS.iter().map(|item| item.name).collect();
        let mut dispatched: Vec<&str> = DISPATCHED_HOST_METHODS.to_vec();
        registry.sort_unstable();
        dispatched.sort_unstable();
        assert_eq!(dispatched, registry);
    }
}
