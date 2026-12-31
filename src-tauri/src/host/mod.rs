//! 宿主事件分发：校验宿主窗口令牌后把请求解码成 `HostRequest` 枚举，再按域交给处理器。
//!
//! 事件名、调用面与入参类型由 `crates/core/src/contract/host_api/events.rs` 定义；
//! 这里的 `match` 对枚举穷尽，漏事件或处理器签名变化都会在编译期暴露。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::HostRequest;
use cogx_core::contract::is_host_event;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::state::ServerState;

mod backup;
mod cache;
mod data;
mod detail;
mod dialog;
mod dock;
mod helper;
mod launcher;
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

/// 分发一条宿主请求：校验宿主窗口令牌，把事件名与数据解码成 `HostRequest` 后穷尽分发。
///
/// 未知事件返回 `NOT_SUPPORTED`，字段不合法返回带事件名的 `INVALID_ARGUMENT`。
pub(crate) async fn dispatch_host(
    state: &Arc<ServerState>,
    identity: &cogx_core::identity::TokenIdentity,
    event: &str,
    data: Value,
) -> anyhow::Result<Value> {
    if !identity.is_host_window() {
        return Err(CogxError::new(
            ErrorCode::PermissionDenied,
            "token is not bound to a host window",
        )
        .into());
    }
    if !is_host_event(event) {
        return Err(CogxError::new(
            ErrorCode::NotSupported,
            format!("event is not supported: {event}"),
        )
        .into());
    }
    let payload = serde_json::json!({ "event": event, "data": data });
    let request: HostRequest = serde_json::from_value(payload).map_err(|error| {
        CogxError::invalid_argument(format!("invalid arguments for {event}: {error}"))
    })?;
    dispatch_host_request(state, identity, request, data).await
}

// 事件枚举到处理器的穷尽分发：新增事件时编译器会在这里强制补一条分支。
async fn dispatch_host_request(
    state: &Arc<ServerState>,
    identity: &cogx_core::identity::TokenIdentity,
    request: HostRequest,
    data: Value,
) -> anyhow::Result<Value> {
    match request {
        HostRequest::WorkspaceList(_) => workspace::handle_workspace_list(state, data).await,
        HostRequest::WorkspaceGet(_) => workspace::handle_workspace_detail(state, data).await,
        HostRequest::WorkspaceCheckPath(_) => {
            workspace::handle_workspace_check_path(state, data).await
        }
        HostRequest::WorkspaceCreate(_) => workspace::handle_workspace_create(state, data).await,
        HostRequest::WorkspaceUpdate(_) => workspace::handle_workspace_set(state, data).await,
        HostRequest::WorkspaceDelete(_) => workspace::handle_workspace_delete(state, data).await,
        HostRequest::WorkspaceOpen(_) => workspace::handle_workspace_open(state, data).await,
        HostRequest::WorkspaceClose(_) => workspace::handle_workspace_close(state, data).await,
        HostRequest::WorkspaceMove(_) => workspace::handle_workspace_move(state, data).await,
        HostRequest::WorkspaceRelocate(_) => {
            workspace::handle_workspace_relocate(state, data).await
        }
        HostRequest::WorkspaceReorder(_) => workspace::handle_workspace_reorder(state, data).await,
        HostRequest::WorkspaceOpenDir(_) => workspace::handle_workspace_open_dir(state, data).await,
        HostRequest::FileList(_) => workspace_files::handle_workspace_files_list(state, data).await,
        HostRequest::FileRead(_) => workspace_files::handle_workspace_files_read(state, data).await,
        HostRequest::FileSearch(_) => {
            workspace_files::handle_workspace_files_search(state, data).await
        }
        HostRequest::FileOpen(_) => workspace_files::handle_workspace_files_open(state, data).await,
        HostRequest::FileOpenWith(_) => {
            workspace_files::handle_workspace_files_open_with(state, data).await
        }
        HostRequest::ViewOpenPreview(_) => {
            workspace_files::handle_workspace_files_open_window(state, data).await
        }
        HostRequest::FileReveal(_) => {
            workspace_files::handle_workspace_files_reveal(state, data).await
        }
        HostRequest::TabList(_) => workspace_files::handle_workspace_tabs_list(state, data).await,
        HostRequest::TabActivate(_) => {
            workspace_files::handle_workspace_tabs_activate(state, data).await
        }
        HostRequest::TabClose(_) => workspace_files::handle_workspace_tabs_close(state, data).await,
        HostRequest::TabCloseAll(_) => {
            workspace_files::handle_workspace_tabs_close_all(state, data).await
        }
        HostRequest::TabReorder(_) => {
            workspace_files::handle_workspace_tabs_reorder(state, data).await
        }
        HostRequest::DataReport(_) => data::handle_data_report(state, data).await,
        HostRequest::DataResiduals(_) => data::handle_data_residuals(state, data).await,
        HostRequest::DataCleanup(_) => data::handle_data_cleanup(state, data).await,
        HostRequest::DataClearSiteData(_) => data::handle_data_clear_site_data(state, data).await,
        HostRequest::SystemGetAutostart(_) => system::handle_system_autostart_get(state).await,
        HostRequest::SystemSetAutostart(_) => {
            system::handle_system_autostart_set(state, data).await
        }
        HostRequest::SystemGetProxy(_) => system::handle_system_proxy_get(state).await,
        HostRequest::ViewOpenDetail(_) => detail::handle_detail_open(state, data).await,
        HostRequest::LauncherList(_) => launcher::handle_launcher_list(state).await,
        HostRequest::LauncherScan(_) => launcher::handle_launcher_scan(state).await,
        HostRequest::LauncherLaunch(_) => launcher::handle_launcher_launch(state, data).await,
        HostRequest::LauncherUnhide(_) => launcher::handle_launcher_unhide(state, data).await,
        HostRequest::LauncherAdd(_) => launcher::handle_launcher_add(state, data).await,
        HostRequest::LauncherUpdate(_) => launcher::handle_launcher_update(state, data).await,
        HostRequest::LauncherDelete(_) => launcher::handle_launcher_delete(state, data).await,
        HostRequest::LogList(_) => logs::handle_log_list(state, data).await,
        HostRequest::LogFilters(_) => logs::handle_log_filters(state).await,
        HostRequest::LogExport(_) => logs::handle_log_export(state, data).await,
        HostRequest::LogReveal(_) => logs::handle_log_open_dir(state, data).await,
        HostRequest::LogCleanup(_) => logs::handle_log_cleanup(state, data).await,
        HostRequest::CacheList(_) => cache::handle_cache_list(state, data).await,
        HostRequest::CacheClean(_) => cache::handle_cache_clean(state, data).await,
        HostRequest::SettingsGet(_) => settings::handle_settings_get(state).await,
        HostRequest::SettingsUpdate(_) => settings::handle_settings_update(state, data).await,
        HostRequest::InterfaceSelect(_) => theme::handle_ui_select(state, data).await,
        HostRequest::ViewOpenControlSettings(_) => {
            window::handle_window_open_control_settings(state, data).await
        }
        HostRequest::ViewOpenWorkshop(_) => window::handle_window_open_workshop(state).await,
        HostRequest::WindowOpenDevtools(_) => {
            ui::handle_window_devtools_open(state, identity, data).await
        }
        HostRequest::WindowMinimize(_) => {
            window::handle_window_minimize(state, identity, data).await
        }
        HostRequest::WindowToggleMaximize(_) => {
            window::handle_window_toggle_maximize(state, identity, data).await
        }
        HostRequest::WindowClose(_) => window::handle_window_close(state, identity, data).await,
        HostRequest::WindowStartDragging(_) => {
            window::handle_window_start_dragging(state, identity, data).await
        }
        HostRequest::WindowStartResizeDragging(_) => {
            window::handle_window_start_resize_dragging(state, identity, data).await
        }
        HostRequest::WindowSetAlwaysOnTop(_) => {
            window::handle_window_set_always_on_top(state, identity, data).await
        }
        HostRequest::WindowGetState(_) => window::handle_window_state(state, identity, data).await,
        HostRequest::ThemeList(_) => theme::handle_theme_list(state, data).await,
        HostRequest::ThemeGet(_) => theme::handle_theme_detail(state, data).await,
        HostRequest::ThemeSelect(_) => theme::handle_theme_select(state, data).await,
        HostRequest::ThemeSaveSchedule(_) => theme::handle_theme_schedule_save(state, data).await,
        HostRequest::ThemeClone(_) => theme::handle_theme_clone(state, data).await,
        HostRequest::ThemeDelete(_) => theme::handle_theme_delete(state, data).await,
        HostRequest::ViewThemeContext(_) => theme::handle_theme_context_update(state, data).await,
        HostRequest::InterfaceList(_) => theme::handle_ui_list(state, data).await,
        HostRequest::InterfaceGet(_) => theme::handle_ui_detail(state, data).await,
        HostRequest::SourceList(_) => source::handle_source_list(state, data).await,
        HostRequest::SourceRegister(_) => source::handle_source_register(state, data).await,
        HostRequest::SourceScan(_) => source::handle_source_rescan(state, data).await,
        HostRequest::SourceRename(_) => source::handle_source_rename(state, data).await,
        HostRequest::SourceReveal(_) => source::handle_source_open_dir(state, data).await,
        HostRequest::SourceRemove(_) => source::handle_source_remove(state, data).await,
        HostRequest::HelperDocs(_) => helper::handle_helper_docs(state).await,
        HostRequest::HelperCopyPrompt(_) => helper::handle_helper_copy(state).await,
        HostRequest::DialogPickDirectory(_) => {
            dialog::handle_dialog_pick_directory(state, data).await
        }
        HostRequest::DialogPickFiles(_) => dialog::handle_dialog_pick_files(state, data).await,
        HostRequest::DialogAlert(_) => dialog::handle_dialog_native_alert(state, data).await,
        HostRequest::DialogResolve(_) => dialog::handle_dialog_resolve(state, identity, data).await,
        HostRequest::PluginList(_) => plugin::handle_plugin_list(state, data).await,
        HostRequest::PluginGet(_) => plugin::handle_plugin_detail(state, data).await,
        HostRequest::PluginUpdate(_) => plugin::handle_plugin_set(state, data).await,
        HostRequest::PluginGetConfig(_) => plugin::handle_plugin_get_config(state, data).await,
        HostRequest::PluginSaveConfig(_) => plugin::handle_plugin_set_config(state, data).await,
        HostRequest::PluginRun(_) => plugin::handle_plugin_run(state, data).await,
        HostRequest::PluginClose(_) => plugin::handle_plugin_close(state, data).await,
        HostRequest::PluginRestart(_) => plugin::handle_plugin_restart(state, data).await,
        HostRequest::PluginDelete(_) => plugin::handle_plugin_delete(state, data).await,
        HostRequest::PluginClone(_) => plugin::handle_plugin_clone(state, data).await,
        HostRequest::PluginReveal(_) => plugin::handle_plugin_open_source_dir(state, data).await,
        HostRequest::InstanceList(_) => {
            plugin::runtime::handle_plugin_instances_list(state, data).await
        }
        HostRequest::InstanceGetWindow(_) => {
            plugin::runtime::handle_plugin_window_get(state, data).await
        }
        HostRequest::InstanceSetWindow(_) => {
            plugin::runtime::handle_plugin_window_update(state, data).await
        }
        HostRequest::InstanceCenter(_) => {
            plugin::runtime::handle_plugin_window_center(state, data).await
        }
        HostRequest::InstanceDevtools(_) => {
            plugin::runtime::handle_plugin_window_devtools(state, data).await
        }
        HostRequest::ImportPrepare(_) => {
            plugin::import::handle_import_prepare_staging(state, data).await
        }
        HostRequest::ImportCommit(_) => plugin::import::handle_import_commit(state, data).await,
        HostRequest::ImportFromPaths(_) => {
            plugin::import::handle_import_from_paths(state, data).await
        }
        HostRequest::ImportFromClipboard(_) => plugin::import::handle_import_clipboard(state).await,
        HostRequest::BackupList(_) => backup::handle_backup_list(state, data).await,
        HostRequest::BackupRestore(_) => backup::handle_backup_restore(state, data).await,
        HostRequest::BackupDelete(_) => backup::handle_backup_delete(state, data).await,
        HostRequest::BackupCleanup(_) => backup::handle_backup_cleanup(state, data).await,
        HostRequest::PresetList(_) => preset::handle_preset_list(state, data).await,
        HostRequest::PresetGet(_) => preset::handle_preset_detail(state, data).await,
        HostRequest::PresetSave(_) => preset::handle_preset_save(state, data).await,
        HostRequest::PresetDelete(_) => preset::handle_preset_delete(state, data).await,
        HostRequest::PresetRun(_) => preset::handle_preset_run(state, data).await,
        HostRequest::PresetClose(_) => preset::handle_preset_close(state, data).await,
        HostRequest::PresetReopen(_) => preset::handle_preset_reopen_slot(state, data).await,
        HostRequest::DockGet(_) => dock::handle_dock_get(state, data).await,
        HostRequest::DockSave(_) => dock::handle_dock_save(state, data).await,
        HostRequest::WallpaperList(_) => wallpaper::handle_wallpaper_list(state, data).await,
        HostRequest::WallpaperUpdate(_) => wallpaper::handle_wallpaper_update(state, data).await,
        HostRequest::WallpaperStart(_) => wallpaper::handle_wallpaper_start(state, data).await,
        HostRequest::WallpaperStop(_) => wallpaper::handle_wallpaper_stop(state, data).await,
        HostRequest::PermissionList(_) => permission::handle_permission_list(state, data).await,
        HostRequest::PermissionGet(_) => permission::handle_permission_detail(state, data).await,
        HostRequest::PermissionEntries(_) => {
            permission::handle_permission_list_entries(state, data).await
        }
        HostRequest::ViewOpenPermission(_) => {
            permission::handle_permission_open_dialog(state, data).await
        }
        HostRequest::PermissionSave(_) => permission::handle_permission_save(state, data).await,
        HostRequest::TrashList(_) => trash::handle_trash_list(state, data).await,
        HostRequest::TrashDelete(_) => trash::handle_trash_soft_delete(state, data).await,
        HostRequest::TrashRestore(_) => trash::handle_trash_restore(state, data).await,
        HostRequest::TrashPurge(_) => trash::handle_trash_purge(state, data).await,
        HostRequest::TrashEmpty(_) => trash::handle_trash_empty(state, data).await,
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
