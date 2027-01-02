pub mod address;
pub mod asset;
pub mod bus;
pub mod cache;
pub mod contract;
pub mod csp;
mod css;
pub mod data;
pub mod dock;
pub mod error;
pub mod file;
pub mod file_open;
pub mod host_route;
pub mod html_inject;
pub mod identity;
pub mod import;
pub mod injection;
pub mod launcher;
pub mod liveness;
pub mod lock;
pub mod logs;
pub mod open_url;
pub mod permission;
pub mod plugin;
pub mod preset;
pub mod publish;
pub mod rate_limit;
pub mod residual;
pub mod runtime;
pub mod settings;
pub mod shortcut;
pub mod source;
pub mod source_identity;
pub mod source_manifest;
pub mod storage;
pub mod text;
pub mod theme;
pub mod time;
pub mod timer;
pub mod trash;
pub mod ui;
pub mod validation;
pub mod wallpaper_slots;
pub mod weblet;
pub mod window_state;
pub mod workspace;
pub mod workspace_explorer;
pub mod workspace_files;

pub use address::{
    CONTROL_WINDOW_LABEL, confirm_window_label, control_url, fault_window_label,
    notification_window_label, preset_wallpaper_url, solo_url, solo_window_label,
    wallpaper_window_label, weblet_window_label, workspace_label, workspace_url,
};
pub use bus::EventBus;
pub use cache::{
    CacheCleanOutcome, cache_report, cache_report_filtered, clean_import_sessions, clear_cache,
    list_import_sessions,
};
pub use contract::{
    CacheListView, DeveloperId, ErrorCode, EventName, GlobalSettings, HelperCopyResult,
    HelperDocView, HelperDocsResult, HostError, ImportHistoryPluginView, ImportHistoryView,
    ImportSessionView, LogCleanupResult, LogEntryView, LogExportResult, LogQueryResult,
    MountPluginView, MountSourceView, MountThemeView, MountUiView, PermissionRecordView,
    PluginDetailView, PluginId, PluginMode, PluginName, PluginNamespace, PluginState,
    PluginUsageView, PluginView, RESERVED_KEYWORDS, ResidualEntryView, ResidualReportView,
    RunningPluginView, SoloWindowState, SourceId, StartupEntry, StartupPhaseView,
    StartupPreferences, StartupTarget, StartupTargetKind, ThemeBackupResidualView, ThemeDetailView,
    ThemeView, UiDetailView, UiLanguage, UiView, WallpaperListResult, WallpaperMonitor,
    WallpaperSlotTarget, WallpaperSlotView, WallpaperTargetKind, WorkspaceDataView, WorkspaceId,
    WorkspaceView,
};
pub use data::{PluginDiskStats, scan_plugin_disk_stats};
pub use dock::DockStore;
pub use error::{CogxError, INTERNAL_ERROR_MESSAGE, host_error_from, host_error_with_detail};
pub use file::{
    AtomicFileWriter, decode_static_path, is_file_within_root, resolve_api_path,
    resolve_within_root, validate_relative_path,
};
pub use host_route::{HostRoute, parse_host};
pub use identity::{
    HOST_DOMAIN, MarkReadyOutcome, Token, TokenIdentity, TokenTable, WindowKind,
    github_source_id_for_repo, normalize_github_repo, plugin_domain, plugin_domain_for_namespace,
    plugin_domain_of,
};
pub use import::{
    ImportCandidate, ImportKind, ImportProgress, ImportProgressPhase, ImportSessionStatus,
    ImportedPlugin, PreparedStaging, StaleSessionOutcome, UploadSessionMeta, create_path_session,
    create_session, import_staging, load_session_meta, prepare_staging, save_session_meta,
    scan_session_candidates, scan_stale_sessions, validate_source_name, validate_staging_id,
};
pub use injection::{
    ASSET_PLACEHOLDER_PREFIX, INJECT_EVENT, WebletAsset, WebletPageContent,
    load_weblet_page_content,
};
pub use liveness::PageStateTracker;
pub use lock::{lock_recover, read_recover, write_recover};
pub use logs::{
    JsonlLogger, LOG_DIR_EXPORTS, LogFilter, LogFilterInput, LogKind, cleanup_logs, export_entries,
    flush_root, latest_startup_phases, read_entries,
};
pub use open_url::{OpenUrlTarget, parse_open_url_target};
pub use permission::{PermissionService, WorkspaceAccess, quota_mb_to_bytes};
pub use plugin::clean::{clean_plugin_name, resolve_unique_plugin_name};
pub use plugin::clone::{ClonedPlugin, clone_plugin};
pub use plugin::config::{
    config_file_path, effective_config, read_config_file, resolve_config, save_config,
};
pub use plugin::icon::resolve_icon_path;
pub use plugin::meta::{parse_index_meta, parse_index_readme};
pub use plugin::store::PluginStore;
pub use plugin::{ScannedPlugin, scan_plugins, scan_prefixed_plugins};
pub use preset::PresetStore;
pub use rate_limit::{
    CONFIRM_RULE, NOTIFY_RULE, OPEN_URL_RULE, PLUGIN_RUN_RULE, RateDecision, RateKey, RateLimiter,
    RateRule,
};
pub use residual::{
    ResidualCleanupOutcome, ResidualScan, cleanup_all_residuals, clear_auth, clear_backups,
    clear_config, clear_storage, scan_residuals,
};
pub use settings::{GlobalSettingsStore, normalize_proxy_url, peek_saved_language};
pub use source::{GitHubSourceRecord, MountSourceRegistry, mount_source_id_for};
pub use storage::{
    DEFAULT_STORAGE_QUOTA_BYTES, MAX_STORAGE_FILE_BYTES, MAX_STORAGE_LIST_ENTRIES, StorageEntry,
    StorageService, StorageUsage,
};
pub use theme::{
    ScannedTheme, ThemeMeta, ThemeScope, ThemeStyle, find_theme, inline_css_url_assets,
    minute_in_schedule_range, normalize_theme_schedule, parse_time_text, read_theme_readme,
    remove_theme_from_schedule, scan_themes, scheduled_theme_for_minute, validate_theme_css,
    validate_theme_id, validate_theme_schedule,
};
pub use timer::{MAX_TIMERS_PER_INSTANCE, TimerFire, TimerKind, TimerOwner, TimerQueue};
pub use trash::{TRASH_WARN_BYTES, TrashService, TrashSnapshot};
pub use ui::{
    ScannedUi, find_ui, read_ui_readme, scan_mount_uis, scan_uis, validate_required_files,
    validate_ui_directory,
};
pub use wallpaper_slots::WallpaperSlotConfig;
pub use wallpaper_slots::WallpaperSlotsStore;
pub use window_state::{
    MAIN_WINDOW_MAX_SIZE, MAIN_WINDOW_MIN_HEIGHT, MAIN_WINDOW_MIN_WIDTH, MonitorRect,
    SOLO_MIN_WIDTH, SoloAppearancePatch, SoloSizeConstraints, load_solo_state, save_solo_state,
    solo_state_path,
};
pub use workspace::{
    WorkspaceLayoutOutcome, WorkspaceOpenOutcome, WorkspaceRegistry, ensure_workspace_layout,
    read_workspace_meta, update_main_window_state, write_workspace_meta,
};
pub use workspace_files::WorkspaceFiles;

// 设计约束：本 crate 及其所有子模块 **严禁** 依赖 Tauri / Webview / 任何平台 UI 库。
// 纯净微内核只做协议契约、核心算法、调度状态机与无平台绑定的安全文件 IO。

// ============================================================================
// 测试辅助模块
// ============================================================================

#[cfg(test)]
pub(crate) mod test_support;
