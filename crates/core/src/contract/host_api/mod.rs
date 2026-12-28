//! Host API 契约：方法名总表与请求参数类型。
//!
//! 宿主 UI 窗口共用同一套 ui-api，方法名集中在这里，分发层从总表校验；
//! 请求参数类型由 ts-rs 生成到前端共享类型目录。

pub mod params;
pub mod results;

pub use super::methods::{HOST_METHODS, host_method, is_host_method};
pub use super::wallpaper::WallpaperListResult;
pub use params::{
    BackupCleanupParams, BackupListParams, BackupRestoreParams, CacheCleanParams, CacheListParams,
    ControlSettingsOpenParams, DataReportParams, DataResidualsParams, DialogConfirmRespondParams,
    DialogFaultResolveParams, DialogNativeAlertParams, DialogPermissionOpenCenterParams,
    DialogPickDirectoryParams, DialogPickFilesParams, DockSetParams, ImportStagingOverride,
    LogCleanupParams, LogExportParams, LogListParams, NotifyAckAction, NotifyAckParams,
    PermissionCspPatch, PermissionListDirsParams, PermissionListParams, PermissionNetworkPatch,
    PermissionUpdateParams, PermissionWorkspacePatch, PluginCloneParams, PluginConfigSetParams,
    PluginImportCommitParams, PluginImportFromPathsParams, PluginImportPrepareParams,
    PluginListParams, PluginOpenParams, PluginRuntimeListParams, PluginRuntimeWindowDevtoolsParams,
    PluginRuntimeWindowModeParams, PluginScopedParams, PluginUpdateParams,
    PluginWindowUpdateParams, PresetListParams, PresetRunModeParams, PresetSetParams,
    PresetSlotParams, PresetTargetParams, SettingsSetParams, SortOrder, SourceMountIdParams,
    SourceMountListParams, SourceMountRegisterParams, SourceMountRenameParams,
    SystemAutostartSetParams, ThemeCloneParams, ThemeContextSetParams, ThemeDeleteParams,
    ThemeDetailParams, ThemeListParams, ThemeScheduleSetParams, ThemeSetParams, TrashEntryParams,
    TrashListParams, TrashSoftDeleteParams, UiDetailParams, UiDevtoolsOpenParams,
    UiLanguageSetParams, UiListParams, UiSetParams, WallpaperDisplayParams, WallpaperListParams,
    WallpaperSetParams, WallpaperStartTargetParams, WindowAlwaysOnTopParams, WindowResizeDirection,
    WindowStartResizeDraggingParams, WorkspaceCleanupParams, WorkspaceCleanupTarget,
    WorkspaceCreateParams, WorkspaceFileListParams, WorkspaceFileOpenParams,
    WorkspaceFileReadParams, WorkspaceFileSearchParams, WorkspaceIdParams, WorkspaceListParams,
    WorkspacePathCheckParams, WorkspacePathParams, WorkspaceReorderParams,
    WorkspaceTabTargetParams, WorkspaceTabsCloseAllParams, WorkspaceTabsReorderParams,
    WorkspaceUpdateParams,
};
pub use results::{
    AutostartResult, BackupListResult, BackupRestoreResult, CacheCleanResult, DataCleanupResult,
    DataClearSiteDataResult, DataReportResult, DataResidualsResult, DialogPickDirectoryResult,
    DialogPickFilesResult, DockResult, LanguageResult, LogFilterOptionsResult,
    MountSourceListResult, MountSourceResult, OkResult, PermissionDirsResult,
    PermissionEntriesResult, PermissionListResult, PermissionRecordResult, PluginCategoryCounts,
    PluginConfigResult, PluginImportClipboardResult, PluginImportCommitResult,
    PluginImportFromPathsResult, PluginImportPrepareResult, PluginListResult, PluginResult,
    PluginRuntimeListResult, PluginRuntimeResult, PluginSoloAppearanceResult, PresetListResult,
    PresetResult, RemovedResult, ResolvedResult, SettingsResult, ThemeListResult, ThemeResult,
    ThemeScheduleResult, TrashEmptyResult, TrashEntryResult, UiListResult, WindowStateResult,
    WorkspaceListResult, WorkspacePathCheckResult, WorkspaceResult,
};

#[cfg(test)]
mod tests;
