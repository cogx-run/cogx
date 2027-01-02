//! Host API 契约：方法名总表与请求参数类型。
//!
//! 宿主 UI 窗口共用同一套 ui-api，方法名集中在这里，分发层从总表校验；
//! 请求参数类型由 ts-rs 生成到前端共享类型目录。

pub mod events;
pub mod params;
pub mod results;

pub use super::wallpaper::WallpaperListResult;
pub use crate::contract::shortcut::{
    ShortcutBinding, ShortcutConflictView, ShortcutEventView, ShortcutListResult, ShortcutScope,
    ShortcutUpdateParams,
};
pub use events::{
    HOST_EVENTS, HostEventSpec, HostEventSurface, HostRequest, NoParams, host_event, is_host_event,
};
pub use params::{
    BackupCleanupParams, BackupDeleteParams, BackupListParams, BackupRestoreParams,
    CacheCleanParams, CacheListParams, ControlSettingsOpenParams, DataReportParams,
    DataResidualsParams, DetailOpenParams, DialogAlertParams, DialogPickDirectoryParams,
    DialogPickFilesParams, DialogResolveParams, DockSaveParams, ImportCommitParams,
    ImportFromPathsParams, ImportPrepareParams, ImportStagingOverride, LauncherAddParams,
    LauncherIdParams, LauncherLaunchParams, LauncherUpdateParams, LogCleanupParams, LogDirTarget,
    LogExportParams, LogFilter, LogListParams, LogOpenDirParams, NotifyAckAction,
    PermissionListParams, PermissionPathParams, PermissionSaveParams, PluginCloneParams,
    PluginConfigSaveParams, PluginInstanceListParams, PluginListParams, PluginRestartParams,
    PluginRunParams, PluginScopedParams, PluginUpdateParams, PluginWindowDevtoolsParams,
    PluginWindowUpdateParams, PresetListParams, PresetRunParams, PresetSaveParams,
    PresetSlotParams, PresetTargetParams, SettingsUpdateParams, SortOrder, SourceIdParams,
    SourceListParams, SourceRegisterParams, SourceRenameParams, SystemAutostartSetParams,
    ThemeCloneParams, ThemeContextUpdateParams, ThemeDeleteParams, ThemeDetailParams,
    ThemeListParams, ThemeScheduleSaveParams, ThemeSelectParams, TrashEntryParams, TrashListParams,
    TrashSoftDeleteParams, UiDetailParams, UiListParams, UiSelectParams, WallpaperDisplayParams,
    WallpaperListParams, WallpaperUpdateParams, WindowAlwaysOnTopParams, WindowDevtoolsOpenParams,
    WindowResizeDirection, WindowStartResizeDraggingParams, WorkshopInstallPluginParams,
    WorkshopOpenPublishDirParams, WorkshopPluginTargetParams, WorkshopPublishAssetCheckParams,
    WorkshopPublishManifestParams, WorkshopPublishPrepareParams, WorkshopPublishVerifyParams,
    WorkshopSourcePrepareParams, WorkshopSourceRepoParams, WorkspaceCleanupParams,
    WorkspaceCleanupTarget, WorkspaceCloseParams, WorkspaceCreateParams, WorkspaceFileCreateParams,
    WorkspaceFileListParams, WorkspaceFileOpenParams, WorkspaceFileOpenWithParams,
    WorkspaceFileReadParams, WorkspaceFileSearchParams, WorkspaceIdParams, WorkspaceListParams,
    WorkspacePathCheckParams, WorkspacePathParams, WorkspaceReorderParams,
    WorkspaceTabTargetParams, WorkspaceTabsCloseAllParams, WorkspaceTabsReorderParams,
    WorkspaceUpdateParams,
};
pub use results::{
    AutostartResult, BackupDeleteResult, BackupListResult, BackupRestoreResult, CacheCleanResult,
    DataCleanupResult, DataClearSiteDataResult, DataResidualsResult, DialogPickDirectoryResult,
    DialogPickFilesResult, ImportClipboardResult, ImportCommitResult, ImportFromPathsResult,
    ImportPrepareResult, LauncherListResult, LogFilterOptionsResult, MountSourceListResult,
    OkResult, PermissionEntriesResult, PermissionListResult, PluginCategoryCounts,
    PluginInstanceListResult, PluginListResult, PluginWindowResult, PresetListResult,
    RemovedResult, ResolvedResult, SystemProxyResult, ThemeListResult, TrashEmptyResult,
    UiListResult, WindowStateResult, WorkspaceCollectionResult, WorkspaceListResult,
    WorkspacePathCheckResult,
};

#[cfg(test)]
mod tests;
