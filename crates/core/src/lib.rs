pub mod bus;
pub mod contract;
pub mod error;
pub mod file;
pub mod identity;
pub mod import;
pub mod liveness;
pub mod permission;
pub mod plugin;
pub mod storage;
pub mod time;
pub mod trash;
pub mod window_state;
pub mod workspace;
pub mod workspace_files;

pub use bus::EventBus;
pub use contract::{
    ErrorCode, EventName, HostError, PluginError, PluginId, PluginMode, PluginName, SourceId,
    WorkspaceId,
};
pub use error::CogxError;
pub use file::{
    AtomicFileWriter, is_file_within_root, resolve_api_path, resolve_within_root,
    validate_relative_path,
};
pub use identity::{
    InstanceTable, MarkReadyOutcome, RunningInstance, Token, TokenIdentity, TokenTable,
    plugin_domain,
};
pub use import::{
    ImportCandidate, ImportKind, ImportProgress, ImportProgressPhase, ImportSessionStatus,
    ImportedPlugin, PreparedStaging, StaleSessionOutcome, UploadSessionMeta,
    create_clipboard_session, create_session, import_staging, load_session_meta, prepare_staging,
    save_session_meta, scan_session_candidates, scan_stale_sessions, validate_source_name,
    validate_staging_id,
};
pub use liveness::HeartbeatTracker;
pub use permission::{
    PERMISSION_ACTION_URL, PermissionService, WorkspaceAccess, quota_mb_to_bytes,
};
pub use plugin::clean::{clean_plugin_name, resolve_unique_plugin_name};
pub use plugin::meta::parse_index_meta;
pub use plugin::store::PluginStore;
pub use storage::{
    DEFAULT_STORAGE_QUOTA_BYTES, MAX_STORAGE_FILE_BYTES, MAX_STORAGE_LIST_ENTRIES, StorageEntry,
    StorageService, StorageUsage,
};
pub use trash::{TRASH_WARN_BYTES, TrashService, TrashSnapshot};
pub use window_state::{
    MonitorRect, SoloSizeConstraints, SoloWindowState, load_solo_state, save_solo_state,
    solo_state_path,
};
pub use workspace::{
    WorkspaceLayoutOutcome, WorkspaceOpenOutcome, WorkspaceRegistry, ensure_workspace_layout,
};
pub use workspace_files::WorkspaceFiles;

/// 微内核门面结构体，所有核心模块围绕它挂载。
///
/// 设计约束：此类型及其所有子模块 **严禁** 依赖 Tauri / Webview / 任何平台 UI 库。
/// 纯净微内核只做协议契约、核心算法、调度状态机与无平台绑定的安全文件 IO。
pub struct CoreContext;

// ============================================================================
// 测试辅助模块
// ============================================================================

#[cfg(test)]
pub(crate) mod test_support;
