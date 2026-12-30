// 宿主 API 响应契约：每个响应字段都定义成可导出的强类型结构，与前端 ui-api 一一对应。
//
// 直接复用已有视图与结果类型的响应不再重复包装；这里只定义信封与最小结果结构。

mod lists;

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::auth::AuthRecord;
use crate::contract::config::PluginConfig;
use crate::contract::control::GlobalSettings;
use crate::contract::control::RunningPluginView;
use crate::contract::control::WorkspaceDataView;
use crate::contract::dock::DockConfig;
use crate::contract::host::PluginView;
use crate::contract::host::WorkspaceView;
use crate::contract::import::ImportCandidateView;
use crate::contract::import::ImportOutcomeView;
use crate::contract::import::ImportPathOutcomeView;
use crate::contract::launcher::LauncherView;
use crate::contract::preset::PresetView;
use crate::contract::source::MountSourceView;
use crate::contract::state::SoloWindowState;
use crate::contract::theme::ThemeScheduleConfig;
use crate::contract::theme::ThemeView;
use crate::contract::trash::TrashEntryView;
use crate::contract::workspace::WorkspaceFileEntry;

pub use lists::{
    BackupListResult, DataResidualsResult, MountSourceListResult, PermissionListResult,
    PluginInstanceListResult, PluginListResult, PresetListResult, ThemeListResult, UiListResult,
    WorkspaceListResult,
};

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

/// `settings.get` / `settings.update` 响应。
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

/// `workspace.check_path` 响应：目录是否可用于登记。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspacePathCheckResult {
    /// 是否合法且未被登记。
    pub valid: bool,
    /// 不合法原因代码：empty / not_found / not_directory / duplicate / dot_directory。
    pub reason: Option<String>,
}

/// `workspace.reorder` 响应：返回重排后的全部工作区资源（不分页）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceCollectionResult {
    /// 重排后的全部工作区。
    pub workspaces: Vec<WorkspaceView>,
}

/// `workspace.detail` / `create` / `update` / `open` / `close` / `move` / `relocate` 响应。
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

/// `plugin.update` / `plugin.clone` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginResult {
    /// 插件资源。
    pub plugin: PluginView,
}

/// `plugin.config.get` / `plugin.config.save` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginConfigResult {
    /// 当前生效的插件配置。
    pub config: PluginConfig,
}

/// `import.prepare` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportPrepareResult {
    /// 暂存会话编号。
    pub staging_id: String,
    /// 上传来源名称。
    pub source_name: String,
    /// 扫描出的导入候选列表。
    pub candidates: Vec<ImportCandidateView>,
}

/// `import.commit` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportCommitResult {
    /// 每个暂存会话的导入结果。
    pub outcomes: Vec<ImportOutcomeView>,
}

/// `import.clipboard` 响应：剪贴板文件路径与文本内容。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportClipboardResult {
    /// 剪贴板中复制的文件或目录路径列表。
    pub paths: Vec<String>,
    /// 剪贴板文本（HTML 或源码片段）。
    pub text: String,
}

/// `import.from_paths` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportFromPathsResult {
    /// 每个本地路径的暂存创建结果。
    pub outcomes: Vec<ImportPathOutcomeView>,
}

/// `plugin.window.center` / `devtools` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginInstanceResult {
    /// 更新后的运行中插件快照。
    pub instance: RunningPluginView,
}

/// `plugin.window.get` / `plugin.window.update` 响应：Solo 外观状态与可选的运行中快照。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginWindowResult {
    /// 插件 Solo 窗口外观与几何状态。
    pub state: SoloWindowState,
    /// 插件当前以 Solo/Weblet 运行时返回最新实例快照；未运行或非 Solo 形态为空。
    pub instance: Option<RunningPluginView>,
}

/// `permission.list_entries` 响应：授权文件树中的目录与文件（不含点开头项）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PermissionEntriesResult {
    /// 当前目录的直接子项，目录在前按名称升序。
    pub entries: Vec<WorkspaceFileEntry>,
}

/// `launcher.list` / `launcher.scan` 响应：全部可用启动器。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LauncherListResult {
    /// 合并内置、系统扫描与手动添加后的启动器列表（不含隐藏项）。
    pub launchers: Vec<LauncherView>,
    /// 被用户隐藏的扫描启动器列表，供「已隐藏」弹窗展示与取消隐藏。
    pub hidden: Vec<LauncherView>,
    /// 是否已经执行过系统扫描；为 false 时界面可自动触发一次扫描。
    pub scanned: bool,
    /// 最近一次系统扫描时间（Unix 毫秒）；从未扫描为空。
    pub scanned_at: Option<i64>,
}

/// `launcher.add` / `launcher.update` 响应：单个启动器最新视图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LauncherResult {
    /// 启动器视图。
    pub launcher: LauncherView,
}

/// `system.system_proxy.get` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SystemProxyResult {
    /// 当前系统手动代理地址；未配置为空。
    pub proxy: Option<String>,
}

/// `backup.restore` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BackupRestoreResult {
    /// 是否回退成功。
    pub restored: bool,
}

/// `backup.delete` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BackupDeleteResult {
    /// 是否删除成功。
    pub deleted: bool,
}

/// `preset.detail` / `preset.set` / `preset.open` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PresetResult {
    /// 分屏预设资源。
    pub preset: PresetView,
}

/// `dock.get` / `dock.set` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DockResult {
    /// 程序坞配置。
    pub dock: DockConfig,
}

/// `permission.detail` / `permission.save` 响应。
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

/// `source.register` / `source.rescan` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MountSourceResult {
    /// 挂载源。
    pub source: MountSourceView,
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
