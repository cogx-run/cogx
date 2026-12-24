pub mod auth;
pub mod bootstrap;
pub mod config;
pub mod control;
pub mod dock;
pub mod error;
pub mod fallback;
pub mod frame;
pub mod host;
pub mod host_api;
pub mod host_event;
pub mod identifiers;
pub mod import;
pub mod instance;
pub mod message;
pub mod plugin;
pub mod preset;
pub mod source;
pub mod state;
pub mod theme;
pub mod trash;
pub mod workspace;

pub use auth::{AuthRecord, WorkspaceGrants};
pub use bootstrap::{
    HostBootstrap, PluginBootstrap, PluginBootstrapInstance, PluginTransportKind,
    build_host_bootstrap, build_plugin_bootstrap, host_bootstrap_json, plugin_bootstrap_json,
};
pub use config::PluginConfig;
pub use control::{
    CacheReportView, ExitMode, GlobalSettings, ImportHistoryPluginView, ImportHistoryView,
    ImportSessionView, LogCleanupResult, LogEntryView, LogExportResult, LogQueryResult,
    PluginDataView, ResidualEntryView, ResidualReportView, RunningPluginView, StartupMode,
    StartupPhaseView, UiLabels, UiLanguage, WorkspaceDataView,
};
pub use dock::{DockConfig, DockEdge, DockItem, DockItemKind};
pub use error::{ErrorCode, HostError};
pub use fallback::{parse_array_keep_valid, parse_json_or_default};
pub use frame::{
    FRAME_HEADER_MAX_BYTES, FRAME_MESSAGE_MAX_BYTES, FRAME_PREFIX_LEN, FRAME_VERSION, FrameKind,
    FrameLayout, encode_frame, parse_frame_layout,
};
pub use host::{BackupCleanupResult, PluginBackupView, PluginView, WorkspaceView};
pub use host_api::{
    HOST_METHODS, HostMethodSpec, HostScopeKind, NotifyAckAction, NotifyAckParams,
    PermissionNetworkPatch, PermissionUpdateParams, PermissionWorkspacePatch,
    PluginConfigSetParams, PluginUpdateParams, PluginUpdatePatch, PluginWindowUpdateParams,
    SettingsSetParams, SourceMountIdParams, SourceMountRegisterParams, SubjectRule,
    SystemAutostartSetParams, WorkspaceCleanupParams, WorkspaceCleanupTarget, WorkspaceRule,
    WorkspaceUpdateParams, host_method_spec,
};
pub use host_event::{HOST_EVENTS, HostEventAudience, HostEventSpec, host_event_spec};
pub use identifiers::{EventName, PluginId, PluginMode, PluginName, SourceId, WorkspaceId};
pub use import::{ImportCandidateView, ImportOutcomeView, ImportedPluginView};
pub use instance::{InstanceState, PageConnectionId};
pub use message::{
    HOST_SENDER, PushFrame, RequestFrame, ResponseErrorFrame, ResponseFrame, ResponseOkFrame,
};
pub use plugin::{
    NetworkPermission, PluginEntry, PluginFault, PluginFaultAction, PluginFaultKind, PluginMeta,
    PluginPermissions, PluginReadme, SoloMeta, WebletMeta, WorkspacePermission,
};
pub use preset::{Preset, PresetId, PresetInput, PresetLayout, PresetPlace, PresetView};
pub use source::{MountPluginView, MountSourceView};
pub use state::{PluginState, SoloWindowState};
pub use theme::{
    DEFAULT_UI_ID, ThemeCloneParams, ThemeDeleteParams, ThemeReadmeParams, ThemeSetParams,
    ThemeView, UiReadmeParams, UiSetParams, UiView,
};
pub use trash::TrashEntryView;
pub use workspace::{
    ExternalEditor, MainWindowState, WorkspaceMeta, WorkspacePreferences, WorkspaceRecord,
};
