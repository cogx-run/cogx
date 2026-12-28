// 宿主 API 响应契约：每个响应字段都定义成可导出的强类型结构，与前端 ui-api 一一对应。
//
// 直接复用已有视图与结果类型的响应不再重复包装；这里只定义信封与最小结果结构。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::auth::AuthRecord;
use crate::contract::config::PluginConfig;
use crate::contract::control::GlobalSettings;
use crate::contract::control::ResidualReportView;
use crate::contract::control::RunningPluginView;
use crate::contract::control::UiLanguage;
use crate::contract::control::WorkspaceDataView;
use crate::contract::dock::DockConfig;
use crate::contract::host::BackupView;
use crate::contract::host::PermissionRecordView;
use crate::contract::host::PluginView;
use crate::contract::host::WorkspaceView;
use crate::contract::import::ImportCandidateView;
use crate::contract::import::ImportOutcomeView;
use crate::contract::import::ImportPathOutcomeView;
use crate::contract::preset::PresetView;
use crate::contract::source::MountSourceView;
use crate::contract::state::SoloWindowState;
use crate::contract::theme::ThemeScheduleConfig;
use crate::contract::theme::ThemeView;
use crate::contract::theme::UiView;
use crate::contract::trash::TrashEntryView;
use crate::contract::workspace::WorkspaceFileEntry;

/// 通用成功响应：`{ ok: true }`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OkResult {
    /// 固定为 true，表示动作完成且无其它结果字段。
    pub ok: bool,
}

/// 通用移除响应：`{ removed: boolean }`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RemovedResult {
    /// 是否移除成功。
    pub removed: bool,
}

/// 宿主窗口状态响应：当前是否最大化与平台标识（macos / windows / linux）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WindowStateResult {
    /// 当前窗口是否最大化。
    pub maximized: bool,
    /// 运行平台标识：`macos` / `windows` / `linux` / `other`。
    pub platform: String,
}

/// 通用回调响应：`{ resolved: boolean }`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResolvedResult {
    /// 是否命中并处理了挂起请求。
    pub resolved: bool,
}

/// `ui.language.get` / `ui.language.set` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LanguageResult {
    /// 当前界面语言。
    pub language: UiLanguage,
}

/// `settings.get` / `settings.set` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SettingsResult {
    /// 完整全局设置。
    pub settings: GlobalSettings,
}

/// `system.autostart.get` / `system.autostart.set` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AutostartResult {
    /// 当前是否开启开机自启。
    pub enabled: bool,
}

/// `workspace.list` / `workspace.reorder` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceListResult {
    /// 工作区资源列表（当前页）。
    pub workspaces: Vec<WorkspaceView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `workspace.check_path` 响应：目录是否可用于登记。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspacePathCheckResult {
    /// 是否合法且未被登记。
    pub valid: bool,
    /// 不合法原因代码：empty / not_found / not_directory / duplicate / dot_directory。
    pub reason: Option<String>,
}

/// `workspace.detail` / `create` / `set` / `open` / `close` / `move` / `relocate` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceResult {
    /// 工作区资源。
    pub workspace: WorkspaceView,
}

/// `data.report` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DataReportResult {
    /// 工作区数据占用报告。
    pub report: WorkspaceDataView,
}

/// `data.residuals` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DataResidualsResult {
    /// 工作区残留数据报告（entries 为当前页）。
    pub report: ResidualReportView,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `data.cleanup` 响应：释放字节数、涉及插件数与残留主题备份数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DataCleanupResult {
    /// 实际释放的磁盘字节数。
    pub freed_bytes: u64,
    /// 被清理数据的插件数量。
    pub plugin_count: u64,
    /// 被清理的残留主题备份数量。
    pub theme_backup_count: u64,
}

/// `data.clear_site_data` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DataClearSiteDataResult {
    /// 是否成功清除站点数据。
    pub cleared: bool,
}

/// `plugin.list` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginListResult {
    /// 插件资源列表（当前页）。
    pub plugins: Vec<PluginView>,
    /// 当前工作区全部插件的来源清单，供前端来源筛选使用。
    pub sources: Vec<String>,
    /// 按分类统计的插件数量（搜索、来源与启用筛选之后，分类筛选之前）。
    pub category_counts: PluginCategoryCounts,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// 插件分类统计：工作区私有、已添加到工作区与未添加。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginCategoryCounts {
    /// 工作区私有插件数量。
    pub private: u64,
    /// 已添加到工作区的插件数量。
    pub added: u64,
    /// 未添加到工作区的插件数量。
    pub not_added: u64,
}

/// `plugin.set` / `plugin.clone` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginResult {
    /// 插件资源。
    pub plugin: PluginView,
}

/// `plugin.config.get` / `plugin.config.set` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginConfigResult {
    /// 当前生效的插件配置。
    pub config: PluginConfig,
}

/// `plugin.import.prepare` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginImportPrepareResult {
    /// 暂存会话编号。
    pub staging_id: String,
    /// 上传来源名称。
    pub source_name: String,
    /// 扫描出的导入候选列表。
    pub candidates: Vec<ImportCandidateView>,
}

/// `plugin.import.commit` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginImportCommitResult {
    /// 每个暂存会话的导入结果。
    pub outcomes: Vec<ImportOutcomeView>,
}

/// `plugin.import.clipboard` 响应：剪贴板文件路径与文本内容。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginImportClipboardResult {
    /// 剪贴板中复制的文件或目录路径列表。
    pub paths: Vec<String>,
    /// 剪贴板文本（HTML 或源码片段）。
    pub text: String,
}

/// `plugin.import.from_paths` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginImportFromPathsResult {
    /// 每个本地路径的暂存创建结果。
    pub outcomes: Vec<ImportPathOutcomeView>,
}

/// `plugin.runtime.list` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginRuntimeListResult {
    /// 运行中插件实例列表（当前页）。
    pub instances: Vec<RunningPluginView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `plugin.runtime.window.set` / `center` / `devtools` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginRuntimeResult {
    /// 更新后的运行中插件快照。
    pub instance: RunningPluginView,
}

/// `plugin.appearance.get` / `plugin.appearance.set` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginSoloAppearanceResult {
    /// 插件 Solo 窗口外观与几何状态。
    pub state: SoloWindowState,
}

/// `permission.list_entries` 响应：授权文件树中的目录与文件（不含点开头项）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PermissionEntriesResult {
    /// 当前目录的直接子项，目录在前按名称升序。
    pub entries: Vec<WorkspaceFileEntry>,
}

/// `backup.list` 响应：按页返回备份快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BackupListResult {
    /// 当前页的备份快照列表。
    pub backups: Vec<BackupView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配筛选条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `backup.restore` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BackupRestoreResult {
    /// 是否回退成功。
    pub restored: bool,
}

/// `preset.list` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PresetListResult {
    /// 场景预设列表（当前页）。
    pub presets: Vec<PresetView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `preset.detail` / `preset.set` / `preset.open` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PresetResult {
    /// 场景预设资源。
    pub preset: PresetView,
}

/// `dock.get` / `dock.set` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DockResult {
    /// 程序坞配置。
    pub dock: DockConfig,
}

/// `permission.list` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PermissionListResult {
    /// 授权记录条目（当前页）。
    pub records: Vec<PermissionRecordView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `permission.detail` / `permission.set` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PermissionRecordResult {
    /// 用户授权记录。
    pub record: AuthRecord,
}

/// `log.filters` 响应：日志筛选下拉选项，全部由 Rust 从日志中收集。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogFilterOptionsResult {
    /// 可用的日志类型。
    pub log_types: Vec<String>,
    /// 可用的日志级别。
    pub levels: Vec<String>,
    /// 出现过日志的工作区短 ID。
    pub workspace_ids: Vec<String>,
    /// 出现过日志的插件来源标识。
    pub sources: Vec<String>,
    /// 可用的日志分区。
    pub partitions: Vec<String>,
}

/// `permission.list_dirs` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PermissionDirsResult {
    /// 直接子目录列表。
    pub dirs: Vec<String>,
}

/// `trash.soft_delete` / `trash.restore` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TrashEntryResult {
    /// 回收站条目。
    pub entry: TrashEntryView,
}

/// `trash.empty` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct TrashEmptyResult {
    /// 清空的条目数量。
    pub removed: u64,
}

/// `cache.clean` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CacheCleanResult {
    /// 清理的导入会话或缓存条目数量。
    pub removed_sessions: u64,
    /// 实际释放的磁盘字节数。
    pub freed_bytes: u64,
}

/// `source.mount.list` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MountSourceListResult {
    /// 挂载源列表（当前页）。
    pub sources: Vec<MountSourceView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `source.mount.register` / `source.mount.rescan` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MountSourceResult {
    /// 挂载源。
    pub source: MountSourceView,
}

/// `theme.list` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThemeListResult {
    /// 主题资源列表（当前页）。
    pub themes: Vec<ThemeView>,
    /// 默认基调色阶预览。
    pub base_preview: crate::contract::ThemePreviewView,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `theme.clone` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThemeResult {
    /// 主题资源。
    pub theme: ThemeView,
}

/// `theme.schedule.set` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThemeScheduleResult {
    /// 主题时间表配置。
    pub schedule: ThemeScheduleConfig,
}

/// `ui.list` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UiListResult {
    /// UI 资源列表（当前页）。
    pub uis: Vec<UiView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `dialog.pick_directory` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DialogPickDirectoryResult {
    /// 选中的绝对路径；取消为空。
    pub path: Option<String>,
}

/// `dialog.pick_files` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DialogPickFilesResult {
    /// 选中的绝对路径列表；取消为空数组。
    pub paths: Vec<String>,
}
