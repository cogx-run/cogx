//! Host API 契约：方法名总表与请求参数类型。
//!
//! 宿主 UI 窗口共用同一套 ui-api，方法名集中在这里，分发层从总表校验；
//! 请求参数类型由 ts-rs 生成到前端共享类型目录。

pub mod params;
pub mod results;

pub use super::methods::{HOST_METHODS, host_method, is_host_method};
pub use params::{
    BackupCleanupParams, BackupListParams, BackupRestoreParams, CacheCleanParams, DataReportParams,
    DialogConfirmRespondParams, DialogFaultResolveParams, DialogNativeAlertParams,
    DialogPermissionOpenCenterParams, DialogPickDirectoryParams, DialogPickFilesParams,
    DockSetParams, LogCleanupParams, LogExportParams, LogListParams, NotifyAckAction,
    NotifyAckParams, PermissionCspPatch, PermissionListDirsParams, PermissionNetworkPatch,
    PermissionUpdateParams, PermissionWorkspacePatch, PluginCloneParams, PluginConfigSetParams,
    PluginImportClipboardParams, PluginImportCommitParams, PluginImportFromPathsParams,
    PluginImportPrepareParams, PluginRuntimeWindowDevtoolsParams, PluginRuntimeWindowModeParams,
    PluginScopedParams, PluginUpdateParams, PluginWindowUpdateParams, PresetSetParams,
    PresetSlotParams, PresetTargetParams, SettingsSetParams, SourceMountIdParams,
    SourceMountRegisterParams, SystemAutostartSetParams, ThemeCloneParams, ThemeDeleteParams,
    ThemeDetailParams, ThemeListParams, ThemeScheduleGetParams, ThemeScheduleSetParams,
    ThemeSetParams, TrashEntryParams, TrashSoftDeleteParams, UiDetailParams, UiDevtoolsOpenParams,
    UiLanguageSetParams, UiSetParams, WorkspaceCleanupParams, WorkspaceCleanupTarget,
    WorkspaceCreateParams, WorkspaceIdParams, WorkspacePathParams, WorkspaceReorderParams,
    WorkspaceUpdateParams,
};
pub use results::{
    AutostartResult, BackupListResult, BackupRestoreResult, CacheCleanResult, DataCleanupResult,
    DataClearSiteDataResult, DataReportResult, DataResidualsResult, DialogPickDirectoryResult,
    DialogPickFilesResult, DockResult, LanguageResult, MountSourceListResult, MountSourceResult,
    OkResult, PermissionDirsResult, PermissionListResult, PermissionRecordResult,
    PluginConfigResult, PluginImportClipboardResult, PluginImportCommitResult,
    PluginImportFromPathsResult, PluginImportPrepareResult, PluginListResult, PluginResult,
    PluginRuntimeListResult, PluginRuntimeResult, PresetListResult, PresetResult, RemovedResult,
    ResolvedResult, SettingsResult, ThemeListResult, ThemeResult, ThemeScheduleResult,
    TrashEmptyResult, TrashEntryResult, UiListResult, WorkspaceListResult, WorkspaceResult,
};

#[cfg(test)]
mod tests;
