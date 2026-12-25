//! Host API 契约：方法名总表与请求参数类型。
//!
//! 宿主 UI 窗口共用同一套 ui-api，方法名集中在这里，分发层从总表校验；
//! 请求参数类型由 ts-rs 生成到前端共享类型目录。

pub mod params;

pub use super::methods::{HOST_METHODS, host_method, is_host_method};
pub use params::{
    BackupCleanupParams, BackupListParams, BackupRestoreParams, CacheCleanParams, DataReportParams,
    DockSetParams, LogCleanupParams, LogExportParams, LogListParams, NotifyAckAction,
    NotifyAckParams, PermissionCspPatch, PermissionListDirsParams, PermissionNetworkPatch,
    PermissionUpdateParams, PermissionWorkspacePatch, PluginCloneParams, PluginConfigSetParams,
    PluginImportClipboardParams, PluginImportCommitParams, PluginImportFromPathsParams,
    PluginImportPrepareParams, PluginRuntimeWindowDevtoolsParams, PluginRuntimeWindowModeParams,
    PluginScopedParams, PluginUpdateParams, PluginWindowUpdateParams, PresetSetParams,
    PresetSlotParams, PresetTargetParams, SettingsSetParams, SourceMountIdParams,
    SourceMountRegisterParams, SystemAutostartSetParams, TrashEntryParams, TrashSoftDeleteParams,
    WorkspaceCleanupParams, WorkspaceCleanupTarget, WorkspaceCreateParams, WorkspaceIdParams,
    WorkspacePathParams, WorkspaceReorderParams, WorkspaceUpdateParams,
};

#[cfg(test)]
mod tests;
