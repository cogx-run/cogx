// 宿主 wire 方法类型映射：方法名 -> 入参与返回类型，类型全部来自 Rust ts-rs 生成物。

import type { AutostartResult } from "@cogx/shared/types/AutostartResult";
import type { BackupCleanupParams } from "@cogx/shared/types/BackupCleanupParams";
import type { BackupCleanupResult } from "@cogx/shared/types/BackupCleanupResult";
import type { BackupDeleteParams } from "@cogx/shared/types/BackupDeleteParams";
import type { BackupDeleteResult } from "@cogx/shared/types/BackupDeleteResult";
import type { BackupListParams } from "@cogx/shared/types/BackupListParams";
import type { BackupListResult } from "@cogx/shared/types/BackupListResult";
import type { BackupRestoreParams } from "@cogx/shared/types/BackupRestoreParams";
import type { BackupRestoreResult } from "@cogx/shared/types/BackupRestoreResult";
import type { CacheCleanParams } from "@cogx/shared/types/CacheCleanParams";
import type { CacheCleanResult } from "@cogx/shared/types/CacheCleanResult";
import type { CacheListParams } from "@cogx/shared/types/CacheListParams";
import type { CacheListView } from "@cogx/shared/types/CacheListView";
import type { ControlSettingsOpenParams } from "@cogx/shared/types/ControlSettingsOpenParams";
import type { DataCleanupResult } from "@cogx/shared/types/DataCleanupResult";
import type { DataClearSiteDataResult } from "@cogx/shared/types/DataClearSiteDataResult";
import type { DataReportParams } from "@cogx/shared/types/DataReportParams";
import type { DataReportResult } from "@cogx/shared/types/DataReportResult";
import type { DataResidualsParams } from "@cogx/shared/types/DataResidualsParams";
import type { DataResidualsResult } from "@cogx/shared/types/DataResidualsResult";
import type { DetailOpenParams } from "@cogx/shared/types/DetailOpenParams";
import type { DialogNativeAlertParams } from "@cogx/shared/types/DialogNativeAlertParams";
import type { DialogPickDirectoryParams } from "@cogx/shared/types/DialogPickDirectoryParams";
import type { DialogPickDirectoryResult } from "@cogx/shared/types/DialogPickDirectoryResult";
import type { DialogPickFilesParams } from "@cogx/shared/types/DialogPickFilesParams";
import type { DialogPickFilesResult } from "@cogx/shared/types/DialogPickFilesResult";
import type { DialogResolveParams } from "@cogx/shared/types/DialogResolveParams";
import type { DockResult } from "@cogx/shared/types/DockResult";
import type { DockSaveParams } from "@cogx/shared/types/DockSaveParams";
import type { HelperCopyResult } from "@cogx/shared/types/HelperCopyResult";
import type { HelperDocsResult } from "@cogx/shared/types/HelperDocsResult";
import type { ImportClipboardResult } from "@cogx/shared/types/ImportClipboardResult";
import type { ImportCommitParams } from "@cogx/shared/types/ImportCommitParams";
import type { ImportCommitResult } from "@cogx/shared/types/ImportCommitResult";
import type { ImportFromPathsParams } from "@cogx/shared/types/ImportFromPathsParams";
import type { ImportFromPathsResult } from "@cogx/shared/types/ImportFromPathsResult";
import type { ImportPrepareParams } from "@cogx/shared/types/ImportPrepareParams";
import type { ImportPrepareResult } from "@cogx/shared/types/ImportPrepareResult";
import type { LauncherAddParams } from "@cogx/shared/types/LauncherAddParams";
import type { LauncherIdParams } from "@cogx/shared/types/LauncherIdParams";
import type { LauncherLaunchParams } from "@cogx/shared/types/LauncherLaunchParams";
import type { LauncherListResult } from "@cogx/shared/types/LauncherListResult";
import type { LauncherResult } from "@cogx/shared/types/LauncherResult";
import type { LauncherUpdateParams } from "@cogx/shared/types/LauncherUpdateParams";
import type { LogCleanupParams } from "@cogx/shared/types/LogCleanupParams";
import type { LogCleanupResult } from "@cogx/shared/types/LogCleanupResult";
import type { LogExportParams } from "@cogx/shared/types/LogExportParams";
import type { LogExportResult } from "@cogx/shared/types/LogExportResult";
import type { LogFilterOptionsResult } from "@cogx/shared/types/LogFilterOptionsResult";
import type { LogListParams } from "@cogx/shared/types/LogListParams";
import type { LogOpenDirParams } from "@cogx/shared/types/LogOpenDirParams";
import type { LogQueryResult } from "@cogx/shared/types/LogQueryResult";
import type { MountSourceListResult } from "@cogx/shared/types/MountSourceListResult";
import type { MountSourceResult } from "@cogx/shared/types/MountSourceResult";
import type { OkResult } from "@cogx/shared/types/OkResult";
import type { PermissionEntriesResult } from "@cogx/shared/types/PermissionEntriesResult";
import type { PermissionListParams } from "@cogx/shared/types/PermissionListParams";
import type { PermissionListResult } from "@cogx/shared/types/PermissionListResult";
import type { PermissionPathParams } from "@cogx/shared/types/PermissionPathParams";
import type { PermissionRecordResult } from "@cogx/shared/types/PermissionRecordResult";
import type { PermissionSaveParams } from "@cogx/shared/types/PermissionSaveParams";
import type { PluginCloneParams } from "@cogx/shared/types/PluginCloneParams";
import type { PluginConfigResult } from "@cogx/shared/types/PluginConfigResult";
import type { PluginConfigSaveParams } from "@cogx/shared/types/PluginConfigSaveParams";
import type { PluginDetailView } from "@cogx/shared/types/PluginDetailView";
import type { PluginInstanceListParams } from "@cogx/shared/types/PluginInstanceListParams";
import type { PluginInstanceListResult } from "@cogx/shared/types/PluginInstanceListResult";
import type { PluginInstanceResult } from "@cogx/shared/types/PluginInstanceResult";
import type { PluginListParams } from "@cogx/shared/types/PluginListParams";
import type { PluginListResult } from "@cogx/shared/types/PluginListResult";
import type { PluginResult } from "@cogx/shared/types/PluginResult";
import type { PluginRestartParams } from "@cogx/shared/types/PluginRestartParams";
import type { PluginRunParams } from "@cogx/shared/types/PluginRunParams";
import type { PluginScopedParams } from "@cogx/shared/types/PluginScopedParams";
import type { PluginUpdateParams } from "@cogx/shared/types/PluginUpdateParams";
import type { PluginWindowDevtoolsParams } from "@cogx/shared/types/PluginWindowDevtoolsParams";
import type { PluginWindowResult } from "@cogx/shared/types/PluginWindowResult";
import type { PluginWindowUpdateParams } from "@cogx/shared/types/PluginWindowUpdateParams";
import type { PresetListParams } from "@cogx/shared/types/PresetListParams";
import type { PresetListResult } from "@cogx/shared/types/PresetListResult";
import type { PresetResult } from "@cogx/shared/types/PresetResult";
import type { PresetRunParams } from "@cogx/shared/types/PresetRunParams";
import type { PresetSaveParams } from "@cogx/shared/types/PresetSaveParams";
import type { PresetSlotParams } from "@cogx/shared/types/PresetSlotParams";
import type { PresetTargetParams } from "@cogx/shared/types/PresetTargetParams";
import type { RemovedResult } from "@cogx/shared/types/RemovedResult";
import type { ResolvedResult } from "@cogx/shared/types/ResolvedResult";
import type { SettingsResult } from "@cogx/shared/types/SettingsResult";
import type { SettingsUpdateParams } from "@cogx/shared/types/SettingsUpdateParams";
import type { SourceIdParams } from "@cogx/shared/types/SourceIdParams";
import type { SourceListParams } from "@cogx/shared/types/SourceListParams";
import type { SourceRegisterParams } from "@cogx/shared/types/SourceRegisterParams";
import type { SourceRenameParams } from "@cogx/shared/types/SourceRenameParams";
import type { SystemAutostartSetParams } from "@cogx/shared/types/SystemAutostartSetParams";
import type { SystemProxyResult } from "@cogx/shared/types/SystemProxyResult";
import type { ThemeCloneParams } from "@cogx/shared/types/ThemeCloneParams";
import type { ThemeContextUpdateParams } from "@cogx/shared/types/ThemeContextUpdateParams";
import type { ThemeDeleteParams } from "@cogx/shared/types/ThemeDeleteParams";
import type { ThemeDetailParams } from "@cogx/shared/types/ThemeDetailParams";
import type { ThemeDetailView } from "@cogx/shared/types/ThemeDetailView";
import type { ThemeListParams } from "@cogx/shared/types/ThemeListParams";
import type { ThemeListResult } from "@cogx/shared/types/ThemeListResult";
import type { ThemeResult } from "@cogx/shared/types/ThemeResult";
import type { ThemeScheduleResult } from "@cogx/shared/types/ThemeScheduleResult";
import type { ThemeScheduleSaveParams } from "@cogx/shared/types/ThemeScheduleSaveParams";
import type { ThemeSelectParams } from "@cogx/shared/types/ThemeSelectParams";
import type { TrashEmptyResult } from "@cogx/shared/types/TrashEmptyResult";
import type { TrashEntryParams } from "@cogx/shared/types/TrashEntryParams";
import type { TrashEntryResult } from "@cogx/shared/types/TrashEntryResult";
import type { TrashListParams } from "@cogx/shared/types/TrashListParams";
import type { TrashListView } from "@cogx/shared/types/TrashListView";
import type { TrashSoftDeleteParams } from "@cogx/shared/types/TrashSoftDeleteParams";
import type { UiDetailParams } from "@cogx/shared/types/UiDetailParams";
import type { UiDetailView } from "@cogx/shared/types/UiDetailView";
import type { UiListParams } from "@cogx/shared/types/UiListParams";
import type { UiListResult } from "@cogx/shared/types/UiListResult";
import type { UiSelectParams } from "@cogx/shared/types/UiSelectParams";
import type { WallpaperDisplayParams } from "@cogx/shared/types/WallpaperDisplayParams";
import type { WallpaperListParams } from "@cogx/shared/types/WallpaperListParams";
import type { WallpaperListResult } from "@cogx/shared/types/WallpaperListResult";
import type { WallpaperUpdateParams } from "@cogx/shared/types/WallpaperUpdateParams";
import type { WindowAlwaysOnTopParams } from "@cogx/shared/types/WindowAlwaysOnTopParams";
import type { WindowDevtoolsOpenParams } from "@cogx/shared/types/WindowDevtoolsOpenParams";
import type { WindowStartResizeDraggingParams } from "@cogx/shared/types/WindowStartResizeDraggingParams";
import type { WindowStateResult } from "@cogx/shared/types/WindowStateResult";
import type { WorkspaceCleanupParams } from "@cogx/shared/types/WorkspaceCleanupParams";
import type { WorkspaceCollectionResult } from "@cogx/shared/types/WorkspaceCollectionResult";
import type { WorkspaceCreateParams } from "@cogx/shared/types/WorkspaceCreateParams";
import type { WorkspaceFileListParams } from "@cogx/shared/types/WorkspaceFileListParams";
import type { WorkspaceFileListResult } from "@cogx/shared/types/WorkspaceFileListResult";
import type { WorkspaceFileOpenParams } from "@cogx/shared/types/WorkspaceFileOpenParams";
import type { WorkspaceFileOpenWithParams } from "@cogx/shared/types/WorkspaceFileOpenWithParams";
import type { WorkspaceFilePreviewResult } from "@cogx/shared/types/WorkspaceFilePreviewResult";
import type { WorkspaceFileReadParams } from "@cogx/shared/types/WorkspaceFileReadParams";
import type { WorkspaceFileSearchParams } from "@cogx/shared/types/WorkspaceFileSearchParams";
import type { WorkspaceFileSearchResult } from "@cogx/shared/types/WorkspaceFileSearchResult";
import type { WorkspaceCloseParams } from "@cogx/shared/types/WorkspaceCloseParams";
import type { WorkspaceIdParams } from "@cogx/shared/types/WorkspaceIdParams";
import type { WorkspaceListParams } from "@cogx/shared/types/WorkspaceListParams";
import type { WorkspaceListResult } from "@cogx/shared/types/WorkspaceListResult";
import type { WorkspacePathCheckParams } from "@cogx/shared/types/WorkspacePathCheckParams";
import type { WorkspacePathCheckResult } from "@cogx/shared/types/WorkspacePathCheckResult";
import type { WorkspacePathParams } from "@cogx/shared/types/WorkspacePathParams";
import type { WorkspaceReorderParams } from "@cogx/shared/types/WorkspaceReorderParams";
import type { WorkspaceResult } from "@cogx/shared/types/WorkspaceResult";
import type { WorkspaceTabTargetParams } from "@cogx/shared/types/WorkspaceTabTargetParams";
import type { WorkspaceTabsCloseAllParams } from "@cogx/shared/types/WorkspaceTabsCloseAllParams";
import type { WorkspaceTabsReorderParams } from "@cogx/shared/types/WorkspaceTabsReorderParams";
import type { WorkspaceTabsResult } from "@cogx/shared/types/WorkspaceTabsResult";
import type { WorkspaceUpdateParams } from "@cogx/shared/types/WorkspaceUpdateParams";

/// 单个宿主方法的契约：入参（无参为 void）与返回类型。
export interface HostMethodContract<Params, Result> {
  params: Params;
  result: Result;
}

/// 宿主 wire 方法到入参/返回类型的完整映射，方法名与 Rust `HOST_METHODS` 一致。
export interface HostMethodMap {
  "workspace.list": HostMethodContract<WorkspaceListParams, WorkspaceListResult>;
  "workspace.detail": HostMethodContract<WorkspaceIdParams, WorkspaceResult>;
  "workspace.check_path": HostMethodContract<WorkspacePathCheckParams, WorkspacePathCheckResult>;
  "workspace.create": HostMethodContract<WorkspaceCreateParams, WorkspaceResult>;
  "workspace.update": HostMethodContract<WorkspaceUpdateParams, WorkspaceResult>;
  "workspace.delete": HostMethodContract<WorkspaceIdParams, OkResult>;
  "workspace.open": HostMethodContract<WorkspaceIdParams, WorkspaceResult>;
  "workspace.close": HostMethodContract<WorkspaceCloseParams, WorkspaceResult>;
  "workspace.move": HostMethodContract<WorkspacePathParams, WorkspaceResult>;
  "workspace.relocate": HostMethodContract<WorkspacePathParams, WorkspaceResult>;
  "workspace.reorder": HostMethodContract<WorkspaceReorderParams, WorkspaceCollectionResult>;
  "workspace.open_dir": HostMethodContract<WorkspaceIdParams, OkResult>;
  "workspace.files.list": HostMethodContract<WorkspaceFileListParams, WorkspaceFileListResult>;
  "workspace.files.read": HostMethodContract<WorkspaceFileReadParams, WorkspaceFilePreviewResult>;
  "workspace.files.search": HostMethodContract<
    WorkspaceFileSearchParams,
    WorkspaceFileSearchResult
  >;
  "workspace.files.open": HostMethodContract<WorkspaceFileOpenParams, WorkspaceTabsResult>;
  "workspace.files.open_with": HostMethodContract<WorkspaceFileOpenWithParams, OkResult>;
  "workspace.files.open_window": HostMethodContract<WorkspaceFileOpenParams, OkResult>;
  "workspace.files.reveal": HostMethodContract<WorkspaceFileOpenParams, OkResult>;
  "workspace.tabs.list": HostMethodContract<WorkspaceIdParams, WorkspaceTabsResult>;
  "workspace.tabs.activate": HostMethodContract<WorkspaceTabTargetParams, WorkspaceTabsResult>;
  "workspace.tabs.close": HostMethodContract<WorkspaceTabTargetParams, WorkspaceTabsResult>;
  "workspace.tabs.reorder": HostMethodContract<WorkspaceTabsReorderParams, WorkspaceTabsResult>;
  "workspace.tabs.close_all": HostMethodContract<WorkspaceTabsCloseAllParams, WorkspaceTabsResult>;

  "data.report": HostMethodContract<DataReportParams, DataReportResult>;
  "data.residuals": HostMethodContract<DataResidualsParams, DataResidualsResult>;
  "data.cleanup": HostMethodContract<WorkspaceCleanupParams, DataCleanupResult>;
  "data.clear_site_data": HostMethodContract<PluginScopedParams, DataClearSiteDataResult>;

  "plugin.list": HostMethodContract<PluginListParams, PluginListResult>;
  "plugin.detail": HostMethodContract<PluginScopedParams, PluginDetailView>;
  "plugin.update": HostMethodContract<PluginUpdateParams, PluginResult>;
  "plugin.config.get": HostMethodContract<PluginScopedParams, PluginConfigResult>;
  "plugin.config.save": HostMethodContract<PluginConfigSaveParams, PluginConfigResult>;
  "plugin.run": HostMethodContract<PluginRunParams, PluginResult>;
  "plugin.close": HostMethodContract<PluginScopedParams, OkResult>;
  "plugin.restart": HostMethodContract<PluginRestartParams, PluginResult>;
  "plugin.delete": HostMethodContract<PluginScopedParams, RemovedResult>;
  "plugin.clone": HostMethodContract<PluginCloneParams, PluginResult>;
  "plugin.open_source_dir": HostMethodContract<PluginScopedParams, OkResult>;
  "plugin.instances.list": HostMethodContract<PluginInstanceListParams, PluginInstanceListResult>;
  "plugin.window.get": HostMethodContract<PluginScopedParams, PluginWindowResult>;
  "plugin.window.update": HostMethodContract<PluginWindowUpdateParams, PluginWindowResult>;
  "plugin.window.center": HostMethodContract<PluginScopedParams, PluginInstanceResult>;
  "plugin.window.devtools": HostMethodContract<PluginWindowDevtoolsParams, PluginInstanceResult>;

  "import.prepare": HostMethodContract<ImportPrepareParams, ImportPrepareResult>;
  "import.commit": HostMethodContract<ImportCommitParams, ImportCommitResult>;
  "import.from_paths": HostMethodContract<ImportFromPathsParams, ImportFromPathsResult>;
  "import.clipboard": HostMethodContract<void, ImportClipboardResult>;

  "backup.list": HostMethodContract<BackupListParams, BackupListResult>;
  "backup.restore": HostMethodContract<BackupRestoreParams, BackupRestoreResult>;
  "backup.delete": HostMethodContract<BackupDeleteParams, BackupDeleteResult>;
  "backup.cleanup": HostMethodContract<BackupCleanupParams, BackupCleanupResult>;

  "preset.list": HostMethodContract<PresetListParams, PresetListResult>;
  "preset.detail": HostMethodContract<PresetTargetParams, PresetResult>;
  "preset.save": HostMethodContract<PresetSaveParams, PresetResult>;
  "preset.delete": HostMethodContract<PresetTargetParams, RemovedResult>;
  "preset.run": HostMethodContract<PresetRunParams, PresetResult>;
  "preset.close": HostMethodContract<PresetTargetParams, PresetResult>;
  "preset.reopen_slot": HostMethodContract<PresetSlotParams, OkResult>;

  "dock.get": HostMethodContract<WorkspaceIdParams, DockResult>;
  "dock.save": HostMethodContract<DockSaveParams, DockResult>;

  "wallpaper.list": HostMethodContract<WallpaperListParams, WallpaperListResult>;
  "wallpaper.update": HostMethodContract<WallpaperUpdateParams, WallpaperListResult>;
  "wallpaper.start": HostMethodContract<WallpaperDisplayParams, WallpaperListResult>;
  "wallpaper.stop": HostMethodContract<WallpaperDisplayParams, WallpaperListResult>;

  "permission.list": HostMethodContract<PermissionListParams, PermissionListResult>;
  "permission.detail": HostMethodContract<PluginScopedParams, PermissionRecordResult>;
  "permission.list_entries": HostMethodContract<PermissionPathParams, PermissionEntriesResult>;
  "permission.open_dialog": HostMethodContract<PluginScopedParams, OkResult>;
  "permission.save": HostMethodContract<PermissionSaveParams, PermissionRecordResult>;

  "trash.list": HostMethodContract<TrashListParams, TrashListView>;
  "trash.soft_delete": HostMethodContract<TrashSoftDeleteParams, TrashEntryResult>;
  "trash.restore": HostMethodContract<TrashEntryParams, TrashEntryResult>;
  "trash.purge": HostMethodContract<TrashEntryParams, RemovedResult>;
  "trash.empty": HostMethodContract<WorkspaceIdParams, TrashEmptyResult>;

  "log.list": HostMethodContract<LogListParams, LogQueryResult>;
  "log.filters": HostMethodContract<void, LogFilterOptionsResult>;
  "log.export": HostMethodContract<LogExportParams, LogExportResult>;
  "log.open_dir": HostMethodContract<LogOpenDirParams, OkResult>;
  "log.cleanup": HostMethodContract<LogCleanupParams, LogCleanupResult>;

  "cache.list": HostMethodContract<CacheListParams, CacheListView>;
  "cache.clean": HostMethodContract<CacheCleanParams, CacheCleanResult>;

  "settings.get": HostMethodContract<void, SettingsResult>;
  "settings.update": HostMethodContract<SettingsUpdateParams, SettingsResult>;

  "system.autostart.get": HostMethodContract<void, AutostartResult>;
  "system.autostart.set": HostMethodContract<SystemAutostartSetParams, AutostartResult>;
  "system.system_proxy.get": HostMethodContract<void, SystemProxyResult>;

  "detail.open": HostMethodContract<DetailOpenParams, OkResult>;

  "launcher.list": HostMethodContract<void, LauncherListResult>;
  "launcher.scan": HostMethodContract<void, LauncherListResult>;
  "launcher.launch": HostMethodContract<LauncherLaunchParams, OkResult>;
  "launcher.unhide": HostMethodContract<LauncherIdParams, RemovedResult>;
  "launcher.add": HostMethodContract<LauncherAddParams, LauncherResult>;
  "launcher.update": HostMethodContract<LauncherUpdateParams, LauncherResult>;
  "launcher.delete": HostMethodContract<LauncherIdParams, RemovedResult>;

  "source.list": HostMethodContract<SourceListParams, MountSourceListResult>;
  "source.register": HostMethodContract<SourceRegisterParams, MountSourceResult>;
  "source.rescan": HostMethodContract<SourceIdParams, MountSourceResult>;
  "source.rename": HostMethodContract<SourceRenameParams, MountSourceResult>;
  "source.open_dir": HostMethodContract<SourceIdParams, OkResult>;
  "source.remove": HostMethodContract<SourceIdParams, RemovedResult>;

  "helper.docs": HostMethodContract<void, HelperDocsResult>;
  "helper.copy": HostMethodContract<void, HelperCopyResult>;

  "theme.list": HostMethodContract<ThemeListParams, ThemeListResult>;
  "theme.detail": HostMethodContract<ThemeDetailParams, ThemeDetailView>;
  "theme.select": HostMethodContract<ThemeSelectParams, OkResult>;
  "theme.schedule.save": HostMethodContract<ThemeScheduleSaveParams, ThemeScheduleResult>;
  "theme.clone": HostMethodContract<ThemeCloneParams, ThemeResult>;
  "theme.delete": HostMethodContract<ThemeDeleteParams, OkResult>;
  "theme.context.update": HostMethodContract<ThemeContextUpdateParams, OkResult>;

  "ui.list": HostMethodContract<UiListParams, UiListResult>;
  "ui.detail": HostMethodContract<UiDetailParams, UiDetailView>;
  "ui.select": HostMethodContract<UiSelectParams, OkResult>;
  "ui.open_control_settings": HostMethodContract<ControlSettingsOpenParams, OkResult>;
  "ui.open_workshop": HostMethodContract<void, OkResult>;

  "window.minimize": HostMethodContract<void, OkResult>;
  "window.toggle_maximize": HostMethodContract<void, WindowStateResult>;
  "window.close": HostMethodContract<void, OkResult>;
  "window.start_dragging": HostMethodContract<void, OkResult>;
  "window.start_resize_dragging": HostMethodContract<WindowStartResizeDraggingParams, OkResult>;
  "window.set_always_on_top": HostMethodContract<WindowAlwaysOnTopParams, OkResult>;
  "window.get_state": HostMethodContract<void, WindowStateResult>;
  "window.devtools.open": HostMethodContract<WindowDevtoolsOpenParams, OkResult>;

  "dialog.pick_directory": HostMethodContract<DialogPickDirectoryParams, DialogPickDirectoryResult>;
  "dialog.pick_files": HostMethodContract<DialogPickFilesParams, DialogPickFilesResult>;
  "dialog.native_alert": HostMethodContract<DialogNativeAlertParams, OkResult>;
  "dialog.resolve": HostMethodContract<DialogResolveParams, ResolvedResult>;
}
