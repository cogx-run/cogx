//! 宿主事件分发：校验宿主窗口令牌后把请求解码成 `HostRequest` 枚举，再按域交给处理器。
//!
//! 事件名、调用面与入参类型由 `crates/core/src/contract/host_api/events.rs` 定义；
//! 这里的 `match` 对枚举穷尽，漏事件或处理器签名变化都会在编译期暴露。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::HostRequest;
use cogx_core::contract::OkResult;
use cogx_core::contract::is_host_event;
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
mod permission;
mod plugin;
mod preset;
mod settings;
mod shortcut;
mod source;
mod system;
mod theme;
mod trash;
mod ui;
mod wallpaper;
pub(crate) mod window;
mod workshop;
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
    let audited = cogx_core::contract::host_event_audited(event);
    let outcome = dispatch_host_request(state, identity, request).await;
    if audited {
        log_host_audit(state, event, &outcome);
    }
    outcome
}

// 宿主状态变更事件的成功与失败都写系统审计日志；查询类事件不调用这里。
fn log_host_audit(state: &ServerState, event: &str, outcome: &anyhow::Result<Value>) {
    match outcome {
        Ok(_) => {
            state
                .logger()
                .log_system("info", None, None, event, "OK", Some("source=host_window"));
        }
        Err(error) => {
            let (level, code, detail) = match error.downcast_ref::<CogxError>() {
                Some(host_error) => (
                    host_error.code.log_level(),
                    host_error.code.as_str(),
                    host_error.message.clone(),
                ),
                None => ("error", "INTERNAL", error.to_string()),
            };
            state
                .logger()
                .log_system(level, None, None, event, code, Some(detail.as_str()));
        }
    }
}

// 事件枚举到处理器的穷尽分发：新增事件时编译器会在这里强制补一条分支。
async fn dispatch_host_request(
    state: &Arc<ServerState>,
    identity: &cogx_core::identity::TokenIdentity,
    request: HostRequest,
) -> anyhow::Result<Value> {
    match request {
        HostRequest::WorkspaceList(parsed) => workspace::handle_workspace_list(state, parsed).await,
        HostRequest::WorkspaceGet(parsed) => {
            workspace::handle_workspace_detail(state, parsed).await
        }
        HostRequest::WorkspaceCheckPath(parsed) => {
            workspace::handle_workspace_check_path(state, parsed).await
        }
        HostRequest::WorkspaceCreate(parsed) => {
            workspace::handle_workspace_create(state, parsed).await
        }
        HostRequest::WorkspaceUpdate(parsed) => {
            workspace::handle_workspace_set(state, parsed).await
        }
        HostRequest::WorkspaceDelete(parsed) => {
            workspace::handle_workspace_delete(state, parsed).await
        }
        HostRequest::WorkspaceOpen(parsed) => workspace::handle_workspace_open(state, parsed).await,
        HostRequest::WorkspaceClose(parsed) => {
            workspace::handle_workspace_close(state, parsed).await
        }
        HostRequest::WorkspaceMove(parsed) => workspace::handle_workspace_move(state, parsed).await,
        HostRequest::WorkspaceRelocate(parsed) => {
            workspace::handle_workspace_relocate(state, parsed).await
        }
        HostRequest::WorkspaceReorder(parsed) => {
            workspace::handle_workspace_reorder(state, parsed).await
        }
        HostRequest::WorkspaceOpenDir(parsed) => {
            workspace::handle_workspace_open_dir(state, parsed).await
        }
        HostRequest::FileList(parsed) => {
            workspace_files::handle_workspace_files_list(state, parsed).await
        }
        HostRequest::FileCreate(parsed) => {
            workspace_files::handle_workspace_files_create(state, parsed).await
        }
        HostRequest::FileRead(parsed) => {
            workspace_files::handle_workspace_files_read(state, parsed).await
        }
        HostRequest::FileSearch(parsed) => {
            workspace_files::handle_workspace_files_search(state, parsed).await
        }
        HostRequest::FileOpen(parsed) => {
            workspace_files::handle_workspace_files_open(state, parsed).await
        }
        HostRequest::FileOpenWith(parsed) => {
            workspace_files::handle_workspace_files_open_with(state, parsed).await
        }
        HostRequest::ViewOpenPreview(parsed) => {
            workspace_files::handle_workspace_files_open_window(state, parsed).await
        }
        HostRequest::FileReveal(parsed) => {
            workspace_files::handle_workspace_files_reveal(state, parsed).await
        }
        HostRequest::TabList(parsed) => {
            workspace_files::handle_workspace_tabs_list(state, parsed).await
        }
        HostRequest::TabActivate(parsed) => {
            workspace_files::handle_workspace_tabs_activate(state, parsed).await
        }
        HostRequest::TabClose(parsed) => {
            workspace_files::handle_workspace_tabs_close(state, parsed).await
        }
        HostRequest::TabCloseAll(parsed) => {
            workspace_files::handle_workspace_tabs_close_all(state, parsed).await
        }
        HostRequest::TabReorder(parsed) => {
            workspace_files::handle_workspace_tabs_reorder(state, parsed).await
        }
        HostRequest::DataReport(parsed) => data::handle_data_report(state, parsed).await,
        HostRequest::DataResiduals(parsed) => data::handle_data_residuals(state, parsed).await,
        HostRequest::DataCleanup(parsed) => data::handle_data_cleanup(state, parsed).await,
        HostRequest::DataClearSiteData(parsed) => {
            data::handle_data_clear_site_data(state, parsed).await
        }
        HostRequest::SystemGetAutostart(_) => system::handle_system_autostart_get().await,
        HostRequest::SystemSetAutostart(parsed) => {
            system::handle_system_autostart_set(state, parsed).await
        }
        HostRequest::SystemGetProxy(_) => system::handle_system_proxy_get().await,
        HostRequest::ViewOpenDetail(parsed) => detail::handle_detail_open(state, parsed).await,
        HostRequest::LauncherList(_) => launcher::handle_launcher_list(state).await,
        HostRequest::LauncherScan(_) => launcher::handle_launcher_scan(state).await,
        HostRequest::LauncherLaunch(parsed) => {
            launcher::handle_launcher_launch(state, parsed).await
        }
        HostRequest::LauncherUnhide(parsed) => {
            launcher::handle_launcher_unhide(state, parsed).await
        }
        HostRequest::LauncherAdd(parsed) => launcher::handle_launcher_add(state, parsed).await,
        HostRequest::LauncherUpdate(parsed) => {
            launcher::handle_launcher_update(state, parsed).await
        }
        HostRequest::LauncherDelete(parsed) => {
            launcher::handle_launcher_delete(state, parsed).await
        }
        HostRequest::LogList(parsed) => logs::handle_log_list(state, parsed).await,
        HostRequest::LogFilters(_) => logs::handle_log_filters(state).await,
        HostRequest::LogExport(parsed) => logs::handle_log_export(state, parsed).await,
        HostRequest::LogReveal(parsed) => logs::handle_log_open_dir(state, parsed).await,
        HostRequest::LogCleanup(parsed) => logs::handle_log_cleanup(state, parsed).await,
        HostRequest::CacheList(parsed) => cache::handle_cache_list(state, parsed).await,
        HostRequest::CacheClean(parsed) => cache::handle_cache_clean(state, parsed).await,
        HostRequest::SettingsGet(_) => settings::handle_settings_get(state).await,
        HostRequest::SettingsUpdate(parsed) => {
            settings::handle_settings_update(state, parsed).await
        }
        HostRequest::UiSelect(parsed) => theme::handle_ui_select(state, parsed).await,
        HostRequest::ViewOpenControlSettings(parsed) => {
            window::handle_window_open_control_settings(state, parsed).await
        }
        HostRequest::ViewOpenWorkshop(_) => window::handle_window_open_workshop(state).await,
        HostRequest::WindowOpenDevtools(parsed) => {
            ui::handle_window_devtools_open(state, identity, parsed).await
        }
        HostRequest::WindowMinimize(_) => window::handle_window_minimize(state, identity).await,
        HostRequest::WindowToggleMaximize(_) => {
            window::handle_window_toggle_maximize(state, identity).await
        }
        HostRequest::WindowClose(_) => window::handle_window_close(state, identity).await,
        HostRequest::WindowStartDragging(_) => {
            window::handle_window_start_dragging(state, identity).await
        }
        HostRequest::WindowStartResizeDragging(parsed) => {
            window::handle_window_start_resize_dragging(state, identity, parsed).await
        }
        HostRequest::WindowSetAlwaysOnTop(parsed) => {
            window::handle_window_set_always_on_top(state, identity, parsed).await
        }
        HostRequest::WindowGetState(_) => window::handle_window_state(state, identity).await,
        HostRequest::ThemeList(parsed) => theme::handle_theme_list(state, parsed).await,
        HostRequest::ThemeGet(parsed) => theme::handle_theme_detail(state, parsed).await,
        HostRequest::ThemeSelect(parsed) => theme::handle_theme_select(state, parsed).await,
        HostRequest::ThemeSaveSchedule(parsed) => {
            theme::handle_theme_schedule_save(state, parsed).await
        }
        HostRequest::ThemeClone(parsed) => theme::handle_theme_clone(state, parsed).await,
        HostRequest::ThemeDelete(parsed) => theme::handle_theme_delete(state, parsed).await,
        HostRequest::ViewThemeContext(parsed) => {
            theme::handle_theme_context_update(state, parsed).await
        }
        HostRequest::UiList(parsed) => theme::handle_ui_list(state, parsed).await,
        HostRequest::UiGet(parsed) => theme::handle_ui_detail(state, parsed).await,
        HostRequest::SourceList(parsed) => source::handle_source_list(state, parsed).await,
        HostRequest::SourceRegister(parsed) => source::handle_source_register(state, parsed).await,
        HostRequest::SourceScan(parsed) => source::handle_source_rescan(state, parsed).await,
        HostRequest::SourceRename(parsed) => source::handle_source_rename(state, parsed).await,
        HostRequest::SourceReveal(parsed) => source::handle_source_open_dir(state, parsed).await,
        HostRequest::SourceRemove(parsed) => source::handle_source_remove(state, parsed).await,
        HostRequest::WorkshopPublishView(parsed) => {
            workshop::handle_workshop_publish_view(state, parsed).await
        }
        HostRequest::WorkshopSourcePrepare(parsed) => {
            workshop::handle_workshop_source_prepare(state, parsed).await
        }
        HostRequest::WorkshopSourceTest(parsed) => {
            workshop::handle_workshop_source_test(state, parsed).await
        }
        HostRequest::WorkshopSourceRegister(parsed) => {
            workshop::handle_workshop_source_register(state, parsed).await
        }
        HostRequest::WorkshopOpenPluginCodeDir(parsed) => {
            workshop::handle_workshop_open_plugin_code_dir(state, parsed).await
        }
        HostRequest::WorkshopPluginIcon(parsed) => {
            workshop::handle_workshop_plugin_icon(state, parsed).await
        }
        HostRequest::WorkshopOpenPluginIndex(parsed) => {
            workshop::handle_workshop_open_plugin_index(state, parsed).await
        }
        HostRequest::WorkshopPublishPrepare(parsed) => {
            workshop::handle_workshop_publish_prepare(state, parsed).await
        }
        HostRequest::WorkshopPublishCheckAsset(parsed) => {
            workshop::handle_workshop_publish_check_asset(state, parsed).await
        }
        HostRequest::WorkshopPublishManifest(parsed) => {
            workshop::handle_workshop_publish_manifest(state, parsed).await
        }
        HostRequest::WorkshopOpenPublishDir(parsed) => {
            workshop::handle_workshop_open_publish_dir(state, parsed).await
        }
        HostRequest::WorkshopGithubSources(parsed) => {
            workshop::handle_workshop_github_sources(state, parsed).await
        }
        HostRequest::WorkshopGithubSourceDetail(parsed) => {
            workshop::handle_workshop_github_source_detail(state, parsed).await
        }
        HostRequest::WorkshopSourceUnregister(parsed) => {
            workshop::handle_workshop_source_unregister(state, parsed).await
        }
        HostRequest::WorkshopOpenSourceReleases(parsed) => {
            workshop::handle_workshop_open_source_releases(state, parsed).await
        }
        HostRequest::WorkshopOpenSourceRepo(parsed) => {
            workshop::handle_workshop_open_source_repo(state, parsed).await
        }
        HostRequest::WorkshopSourceCheckRepo(parsed) => {
            workshop::handle_workshop_source_check_repo(state, parsed).await
        }
        HostRequest::WorkshopOpenGithubNewRepo(parsed) => {
            workshop::handle_workshop_open_github_new_repo(state, parsed).await
        }
        HostRequest::WorkshopOpenGithubRepo(parsed) => {
            workshop::handle_workshop_open_github_repo(state, parsed).await
        }
        HostRequest::WorkshopInstallPlugin(parsed) => {
            workshop::handle_workshop_install_plugin(state, parsed).await
        }
        HostRequest::WorkshopUninstallPlugin(parsed) => {
            workshop::handle_workshop_uninstall_plugin(state, parsed).await
        }
        HostRequest::WorkshopCheckUpdates(parsed) => {
            workshop::handle_workshop_check_updates(state, parsed).await
        }
        HostRequest::HelperDocs(_) => helper::handle_helper_docs(state).await,
        HostRequest::HelperCopyPrompt(_) => helper::handle_helper_copy(state).await,
        HostRequest::HelperDownloadTypes(_) => helper::handle_helper_download_types(state).await,
        HostRequest::ShortcutList(_) => shortcut::handle_shortcut_list(state).await,
        HostRequest::ShortcutUpdate(parsed) => {
            shortcut::handle_shortcut_update(state, parsed).await
        }
        HostRequest::ShortcutReset(_) => shortcut::handle_shortcut_reset(state).await,
        HostRequest::DialogPickDirectory(parsed) => {
            dialog::handle_dialog_pick_directory(state, parsed).await
        }
        HostRequest::DialogPickFiles(parsed) => {
            dialog::handle_dialog_pick_files(state, parsed).await
        }
        HostRequest::DialogAlert(parsed) => dialog::handle_dialog_alert(state, parsed).await,
        HostRequest::DialogResolve(parsed) => {
            dialog::handle_dialog_resolve(state, identity, parsed).await
        }
        HostRequest::PluginList(parsed) => plugin::handle_plugin_list(state, parsed).await,
        HostRequest::PluginGet(parsed) => plugin::handle_plugin_detail(state, parsed).await,
        HostRequest::PluginUpdate(parsed) => plugin::handle_plugin_set(state, parsed).await,
        HostRequest::PluginGetConfig(parsed) => {
            plugin::handle_plugin_get_config(state, parsed).await
        }
        HostRequest::PluginSaveConfig(parsed) => {
            plugin::handle_plugin_set_config(state, parsed).await
        }
        HostRequest::PluginRun(parsed) => plugin::handle_plugin_run(state, parsed).await,
        HostRequest::PluginClose(parsed) => plugin::handle_plugin_close(state, parsed).await,
        HostRequest::PluginRestart(parsed) => plugin::handle_plugin_restart(state, parsed).await,
        HostRequest::PluginDelete(parsed) => plugin::handle_plugin_delete(state, parsed).await,
        HostRequest::PluginClone(parsed) => plugin::handle_plugin_clone(state, parsed).await,
        HostRequest::PluginReveal(parsed) => {
            plugin::handle_plugin_open_source_dir(state, parsed).await
        }
        HostRequest::InstanceList(parsed) => {
            plugin::runtime::handle_plugin_instances_list(state, parsed).await
        }
        HostRequest::InstanceGetWindow(parsed) => {
            plugin::runtime::handle_plugin_window_get(state, parsed).await
        }
        HostRequest::InstanceSetWindow(parsed) => {
            plugin::runtime::handle_plugin_window_update(state, parsed).await
        }
        HostRequest::InstanceCenter(parsed) => {
            plugin::runtime::handle_plugin_window_center(state, parsed).await
        }
        HostRequest::InstanceDevtools(parsed) => {
            plugin::runtime::handle_plugin_window_devtools(state, parsed).await
        }
        HostRequest::ImportPrepare(parsed) => {
            plugin::import::handle_import_prepare_staging(state, parsed).await
        }
        HostRequest::ImportCommit(parsed) => {
            plugin::import::handle_import_commit(state, parsed).await
        }
        HostRequest::ImportFromPaths(parsed) => {
            plugin::import::handle_import_from_paths(state, parsed).await
        }
        HostRequest::ImportFromClipboard(_) => plugin::import::handle_import_clipboard(state).await,
        HostRequest::BackupList(parsed) => backup::handle_backup_list(state, parsed).await,
        HostRequest::BackupRestore(parsed) => backup::handle_backup_restore(state, parsed).await,
        HostRequest::BackupDelete(parsed) => backup::handle_backup_delete(state, parsed).await,
        HostRequest::BackupCleanup(parsed) => backup::handle_backup_cleanup(state, parsed).await,
        HostRequest::PresetList(parsed) => preset::handle_preset_list(state, parsed).await,
        HostRequest::PresetGet(parsed) => preset::handle_preset_detail(state, parsed).await,
        HostRequest::PresetSave(parsed) => preset::handle_preset_save(state, parsed).await,
        HostRequest::PresetDelete(parsed) => preset::handle_preset_delete(state, parsed).await,
        HostRequest::PresetRun(parsed) => preset::handle_preset_run(state, parsed).await,
        HostRequest::PresetClose(parsed) => preset::handle_preset_close(state, parsed).await,
        HostRequest::PresetReopen(parsed) => preset::handle_preset_reopen_slot(state, parsed).await,
        HostRequest::DockGet(parsed) => dock::handle_dock_get(state, parsed).await,
        HostRequest::DockSave(parsed) => dock::handle_dock_save(state, parsed).await,
        HostRequest::WallpaperList(parsed) => wallpaper::handle_wallpaper_list(state, parsed).await,
        HostRequest::WallpaperUpdate(parsed) => {
            wallpaper::handle_wallpaper_update(state, parsed).await
        }
        HostRequest::WallpaperStart(parsed) => {
            wallpaper::handle_wallpaper_start(state, parsed).await
        }
        HostRequest::WallpaperStop(parsed) => wallpaper::handle_wallpaper_stop(state, parsed).await,
        HostRequest::PermissionList(parsed) => {
            permission::handle_permission_list(state, parsed).await
        }
        HostRequest::PermissionGet(parsed) => {
            permission::handle_permission_detail(state, parsed).await
        }
        HostRequest::PermissionEntries(parsed) => {
            permission::handle_permission_list_entries(state, parsed).await
        }
        HostRequest::ViewOpenPermission(parsed) => {
            permission::handle_permission_open_dialog(state, parsed).await
        }
        HostRequest::PermissionSave(parsed) => {
            permission::handle_permission_save(state, parsed).await
        }
        HostRequest::TrashList(parsed) => trash::handle_trash_list(state, parsed).await,
        HostRequest::TrashDelete(parsed) => trash::handle_trash_soft_delete(state, parsed).await,
        HostRequest::TrashRestore(parsed) => trash::handle_trash_restore(state, parsed).await,
        HostRequest::TrashPurge(parsed) => trash::handle_trash_purge(state, parsed).await,
        HostRequest::TrashEmpty(parsed) => trash::handle_trash_empty(state, parsed).await,
    }
}

/// 构造统一的成功响应 `{ ok: true }`。
pub(super) fn ok_result() -> anyhow::Result<Value> {
    result_value(OkResult { ok: true })
}

/// 把宿主响应契约结构序列化成 JSON，保证响应字段与生成的 TS 结果类型同源。
pub(crate) fn result_value<T: serde::Serialize>(value: T) -> anyhow::Result<Value> {
    Ok(serde_json::to_value(value)?)
}
