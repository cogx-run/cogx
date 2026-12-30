use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

use super::identifiers::{PluginId, PluginMode, PluginName, SourceId, WorkspaceId};
use super::instance::InstanceState;
use super::preset::PresetId;
use super::state::SoloWindowState;

/// 随 CogX 启动的目标类型：插件或分屏预设。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StartupTargetKind {
    /// 启动单个插件。
    Plugin,
    /// 启动分屏预设。
    Preset,
}

/// 随 CogX 启动的单个目标。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StartupTarget {
    /// 目标类型。
    pub kind: StartupTargetKind,
    /// 插件标识或分屏预设短 ID。
    pub target_id: String,
}

/// 随 CogX 启动的一行配置：工作区与可选目标；目标为空表示只启动工作区主窗。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StartupEntry {
    /// 该行是否启用。
    #[serde(default)]
    pub enabled: bool,
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 可选插件或分屏预设目标。
    #[serde(default)]
    pub target: Option<StartupTarget>,
}

/// 启动偏好：是否启动控制中心与随 CogX 启动的条目列表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct StartupPreferences {
    /// 启动时是否打开控制中心。
    pub open_control_center: bool,
    /// 随 CogX 启动的条目列表。
    pub entries: Vec<StartupEntry>,
}

impl Default for StartupPreferences {
    fn default() -> Self {
        Self {
            open_control_center: true,
            entries: Vec::new(),
        }
    }
}

/// 退出偏好：常驻系统托盘或关掉最后一个主窗后彻底退出。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExitMode {
    /// 默认：关掉所有窗口后仍在后台运行，托盘图标常驻。
    #[default]
    KeepInTray,
    /// 关掉最后一个主窗后彻底退出 CogX。
    QuitOnLastWindow,
}

/// 界面语言：只保存具体语言代码，不存在 system 选项。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum UiLanguage {
    /// 简体中文。
    #[default]
    ZhCn,
    /// English。
    En,
}

impl UiLanguage {
    /// 语言代码的稳定文本，与序列化结果保持一致。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ZhCn => "zh-cn",
            Self::En => "en",
        }
    }
}

/// 全局设置（`~/.cogx_global/settings.json`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct GlobalSettings {
    /// 启动偏好：是否启动控制中心与随 CogX 启动的条目。
    pub startup: StartupPreferences,
    /// 界面语言；启动初始化时若为空则按系统 locale 写入具体语言代码，写回后始终非空。
    pub language: Option<UiLanguage>,
    /// 退出偏好：常驻托盘或关掉最后一个主窗后彻底退出。
    pub exit_mode: ExitMode,
    /// 网络代理地址（HTTP 或 SOCKS5）；为空表示直连。
    pub network_proxy: Option<String>,
    /// 当前启用的 UI 标识，缺省为内置 `built-in.origin`。
    pub ui: String,
    /// 控制中心自身使用的主题标识；为空表示无主题。
    pub theme: String,
    /// 控制中心主题时间表，由 Rust 统一调度。
    pub theme_schedule: crate::contract::ThemeScheduleConfig,
    /// 开发者模式：开启后在宿主窗口与一般插件 Solo 窗口显示开发者工具栏；默认关闭。
    pub developer_mode: bool,
    /// 控制中心侧栏展开时的宽度（像素）；折叠状态只存在窗口内，不落盘。
    pub control_sidebar_width: u32,
    /// 工作区主窗侧栏展开时的宽度（像素）；折叠状态只存在窗口内，不落盘。
    pub workspace_sidebar_width: u32,
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            startup: StartupPreferences::default(),
            language: None,
            exit_mode: ExitMode::KeepInTray,
            network_proxy: None,
            ui: crate::contract::DEFAULT_UI_ID.to_string(),
            theme: String::new(),
            theme_schedule: crate::contract::ThemeScheduleConfig::default(),
            developer_mode: false,
            control_sidebar_width: 220,
            workspace_sidebar_width: 240,
        }
    }
}

/// 插件最近一次启动的单个阶段耗时。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct StartupPhaseView {
    /// 阶段名：`plugin_api_ready` / `page_ready` 等。
    pub phase: String,
    /// 距实例登记时刻的耗时（毫秒）。
    pub elapsed_ms: u64,
    /// 该阶段记录的日志级别。
    pub level: String,
    /// 可选的阶段说明（例如超时原因）。
    pub message: Option<String>,
    /// 记录时间（ISO 字符串）。
    pub time: String,
}

/// 数据管理里单个插件的原始占用与指标。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginUsageView {
    /// 插件标识 `<source>.<plugin-name>`。
    pub plugin_id: PluginId,
    /// 插件源码目录占用字节数。
    pub code_bytes: u64,
    /// 插件存储目录占用字节数。
    pub data_bytes: u64,
    /// 存储目录最近一次写入时间（Unix 毫秒）；从未写入为空。
    pub last_write_at: Option<i64>,
    /// 按实例内存估算字节数；平台拿不到时为空。
    pub memory_bytes: Option<u64>,
    /// 最近一次启动的各阶段耗时。
    pub startup_phases: Vec<StartupPhaseView>,
}

/// 工作区数据管理报告：只含 Rust 采集的原始占用数据，合计与展示由前端组合。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceDataView {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 按占用从大到小排序的插件占用列表。
    pub plugins: Vec<PluginUsageView>,
    /// CogX 自身进程内存占用；只在界面展示，不写入日志。
    pub cogx_memory_bytes: Option<u64>,
    /// 本次采集时间（Unix 毫秒）。
    pub collected_at: i64,
}

/// 运行中的插件实例视图：形态、运行时长与 Solo/Weblet 窗口外观。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RunningPluginView {
    /// 插件标识 `<source>.<plugin-name>`。
    pub plugin_id: PluginId,
    /// 展示名称。
    pub title: String,
    /// 当前运行形态。
    pub mode: PluginMode,
    /// 是否为 Weblet（网页小窗）。
    pub is_weblet: bool,
    /// 实例生命周期状态。
    pub state: InstanceState,
    /// 实例启动时间（Unix 毫秒）。
    pub started_at: Option<i64>,
    /// 启动代次：每次启动或重启自增，前端据此判断承载页面是否需要重新加载。
    pub launch_id: u64,
    /// 由哪个分屏预设启动；不是预设启动为空。
    pub preset_id: Option<PresetId>,
    /// Solo/Weblet 窗口状态；Dock 形态为空。
    pub solo_window: Option<SoloWindowState>,
    /// 是否允许透明窗口：仅显式声明 `meta.solo.transparent` 的一般插件 Solo 窗口为 true，Weblet 恒为 false。
    pub transparent_allowed: bool,
    /// Solo 窗口开发者工具是否打开；Dock 形态恒为 false。
    pub devtools_open: bool,
    /// 按进程增量粗估的内存字节数；平台拿不到或尚未采样为空。
    pub memory_bytes: Option<u64>,
    /// 令牌是否就绪：运行中实例恒为 true。
    pub token_ready: bool,
    /// 插件 API 是否就绪：完成 ready 握手后为 true。
    pub api_ready: bool,
    /// 页面是否就绪：首次 page_ready 上报后为 true。
    pub page_ready: bool,
}

/// 残留数据扫描到的一条待清理插件记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResidualEntryView {
    /// 插件标识 `<source>.<plugin-name>`。
    pub plugin_id: PluginId,
    /// 插件名（标识中点后的部分）。
    pub plugin_name: PluginName,
    /// 插件来源标识。
    pub source: SourceId,
    /// 本机是否存在可用的插件源码目录。
    pub has_code: bool,
    /// `storage/<plugin_id>/` 是否存在。
    pub has_storage: bool,
    /// `auth/<plugin_id>.json` 是否存在。
    pub has_auth: bool,
    /// `config/<plugin_id>.json` 是否存在。
    pub has_config: bool,
    /// `backups/<plugin_id>/` 是否存在。
    pub has_backups: bool,
    /// 该插件残留文件合计字节数。
    pub size_bytes: u64,
}

/// 残留的主题备份条目：主题已不存在但备份目录仍保留。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThemeBackupResidualView {
    /// 主题标识 `<source>.<theme-name>`。
    pub theme_id: String,
    /// 备份快照数量。
    pub backup_count: u64,
    /// 该主题备份合计字节数。
    pub size_bytes: u64,
}

/// 工作区残留数据报告。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ResidualReportView {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 扫描到的插件残留条目列表。
    pub entries: Vec<ResidualEntryView>,
    /// 主题已不存在的备份目录列表。
    pub theme_backups: Vec<ThemeBackupResidualView>,
    /// 本次扫描时间（Unix 毫秒）。
    pub collected_at: i64,
}

/// 导入历史里的单个插件映射（无原始名）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportHistoryPluginView {
    /// 插件来源标识。
    pub source: SourceId,
    /// 插件名（标识中点后的部分）。
    pub plugin_name: PluginName,
}

/// 导入历史里的单个主题映射（无原始名）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportHistoryThemeView {
    /// 主题来源标识。
    pub source: SourceId,
    /// 主题名（标识中点后的部分）。
    pub theme_name: PluginName,
}

/// 一次成功导入的历史记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportHistoryView {
    /// 导入到的目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 导入完成时间（Unix 毫秒）。
    pub imported_at: i64,
    /// 本次导入生成的插件标识列表。
    pub plugins: Vec<ImportHistoryPluginView>,
    /// 本次导入生成的主题标识列表。
    pub themes: Vec<ImportHistoryThemeView>,
}

/// 缓存管理里的导入会话视图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ImportSessionView {
    /// 暂存会话编号，对应 `cache/import/<staging_id>/`。
    pub staging_id: String,
    /// `zip` / `html` / `directory`；损坏会话为 `unknown`。
    pub kind: String,
    /// 上传的原始文件名或来源名。
    pub source_name: String,
    /// 会话状态；损坏会话为 `corrupted`。
    pub status: String,
    /// 会话错误信息；正常会话为空。
    pub error: Option<String>,
    /// 暂存内容字节数。
    pub size_bytes: u64,
    /// 暂存内容文件数。
    pub file_count: u64,
    /// 会话目录占用字节数。
    pub dir_bytes: u64,
    /// 会话创建时间（Unix 毫秒）。
    pub created_at: i64,
    /// 会话最近更新时间（Unix 毫秒）。
    pub updated_at: i64,
    /// 该会话已完成的导入历史。
    pub imports: Vec<ImportHistoryView>,
}

/// 程序启动器扫描缓存视图：扫描应用数量、占用体积与最近扫描时间。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LauncherCacheView {
    /// 缓存中的扫描应用数量。
    pub count: u64,
    /// 缓存目录占用字节数。
    pub size_bytes: u64,
    /// 最近一次扫描时间（Unix 毫秒）；无缓存为 0。
    pub updated_at: i64,
}

/// 全局缓存管理列表：缓存根目录、分页导入会话、程序启动器扫描缓存与全量占用统计。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CacheListView {
    /// 全局缓存根目录文本。
    pub cache_root: String,
    /// 当前页的导入会话列表（按最近更新时间倒序）。
    pub sessions: Vec<ImportSessionView>,
    /// 全部缓存条目占用字节数合计（导入会话 + 程序启动器扫描缓存）。
    pub total_bytes: u64,
    /// 程序启动器扫描缓存摘要。
    pub launcher_cache: LauncherCacheView,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的会话总数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// 一条日志记录的统一视图。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogEntryView {
    /// 记录时间（ISO 字符串）。
    pub time: String,
    /// 日志级别：`info` / `warn` / `error`。
    pub level: String,
    /// `system` / `startup` / `usage`。
    pub log_type: String,
    /// 关联的工作区短 ID；全局记录为空。
    pub workspace_id: Option<String>,
    /// 关联的插件标识；无插件归属为空。
    pub plugin_id: Option<String>,
    /// 日志分区：core / window / web / plugin，由事件名推导。
    pub partition: String,
    /// 系统日志事件名或启动阶段名。
    pub event: Option<String>,
    /// 执行结果或错误码。
    pub result: Option<String>,
    /// 可选的说明或错误信息（已脱敏）。
    pub message: Option<String>,
    /// 启动阶段或耗时记录（毫秒）。
    pub elapsed_ms: Option<u64>,
    /// 原始 JSON 记录，供展开查看全部字段。
    #[ts(type = "Record<string, unknown>")]
    pub raw: Value,
}

/// 日志分页查询结果（按时间倒序）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogQueryResult {
    /// 当前页的日志记录。
    pub entries: Vec<LogEntryView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配筛选条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// 日志导出结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogExportResult {
    /// 导出文件在 `<logs>/exports/` 下的路径。
    pub path: String,
    /// 导出记录条数。
    pub count: u64,
    /// 导出文件字节数。
    pub bytes: u64,
}

/// 日志清理结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LogCleanupResult {
    /// 按筛选条件逐条清理掉的日志条数。
    pub deleted_entries: u64,
    /// 删除的日志文件数（整文件清空时计入）。
    pub deleted_files: u64,
    /// 释放的磁盘字节数。
    pub freed_bytes: u64,
}

#[cfg(test)]
mod tests;
