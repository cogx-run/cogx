// 其他资源请求参数：权限、弹窗、设置、系统、挂载源、备份、预设、插件坞、回收站、日志与缓存。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::auth::AuthRecord;
use crate::contract::control::ExitMode;
use crate::contract::control::StartupPreferences;
use crate::contract::control::UiLanguage;
use crate::contract::dock::DockConfig;
use crate::contract::host::BackupKind;
use crate::contract::identifiers::PluginId;
use crate::contract::identifiers::PluginMode;
use crate::contract::identifiers::SourceId;
use crate::contract::identifiers::WorkspaceId;
use crate::contract::preset::PresetId;
use crate::contract::preset::PresetInput;

use super::deserialize_nullable_string;
use super::is_false;

/// `permission.save` 请求：提交完整授权记录，由 Rust 校验、归一化并一次性落盘。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PermissionSaveParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 用户编辑后的完整授权记录。
    pub record: AuthRecord,
}

/// `settings.update` 请求：未提供的字段保持不变；`network_proxy` 传 `null` 清除代理。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct SettingsUpdateParams {
    /// 启动偏好；不传表示不改。
    #[serde(default)]
    pub startup: Option<StartupPreferences>,
    /// 退出偏好；不传表示不改。
    #[serde(default)]
    pub exit_mode: Option<ExitMode>,
    /// 网络代理地址；不传表示不改，传 `null` 清除。
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    pub network_proxy: Option<Option<String>>,
    /// 开发者模式开关；不传表示不改。
    #[serde(default)]
    pub developer_mode: Option<bool>,
    /// 界面语言；不传表示不改。
    #[serde(default)]
    pub language: Option<UiLanguage>,
    /// 控制中心侧栏宽度（像素）；不传表示不改。
    #[serde(default)]
    pub control_sidebar_width: Option<u32>,
    /// 工作区主窗侧栏宽度（像素）；不传表示不改。
    #[serde(default)]
    pub workspace_sidebar_width: Option<u32>,
}

/// `system.autostart.set` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct SystemAutostartSetParams {
    /// 是否开启开机自启。
    pub enabled: bool,
}

/// `source.register` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct SourceRegisterParams {
    /// 本地目录路径。
    pub path: String,
    /// 挂载源名称；仅首次登记时生效，登记后不可修改。
    #[serde(default)]
    pub title: Option<String>,
}

/// `source.rescan` / `source.remove` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct SourceIdParams {
    /// 挂载源标识。
    pub source_id: SourceId,
}

/// `source.rename` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct SourceRenameParams {
    /// 挂载源标识。
    pub source_id: SourceId,
    /// 新的挂载源名称。
    pub title: String,
}

/// `backup.list` 请求：筛选条件加分页参数。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct BackupListParams {
    /// 目标工作区短 ID；缺省表示全部工作区与全局主题备份。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 目标备份类别；缺省表示插件与主题都列出。
    #[serde(default)]
    pub kind: Option<BackupKind>,
    /// 目标标识：插件标识或主题标识；缺省表示全部。
    #[serde(default)]
    pub target_id: Option<String>,
    /// 页码，从 1 开始；缺省为 1。
    #[serde(default)]
    #[ts(optional)]
    pub page: Option<u64>,
    /// 每页条数，缺省 30，最大 200。
    #[serde(default)]
    #[ts(optional)]
    pub page_size: Option<u64>,
}

/// `cache.list` 请求：分页参数。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct CacheListParams {
    /// 页码，从 1 开始；缺省为 1。
    #[serde(default)]
    #[ts(optional)]
    pub page: Option<u64>,
    /// 每页条数，缺省 30，最大 200。
    #[serde(default)]
    #[ts(optional)]
    pub page_size: Option<u64>,
    /// 会话状态筛选；缺省表示全部。
    #[serde(default)]
    #[ts(optional)]
    pub status: Option<String>,
    /// 关键字搜索：匹配来源名、暂存编号与类型。
    #[serde(default)]
    #[ts(optional)]
    pub search: Option<String>,
}

/// `trash.list` 请求：工作区、搜索、排序与分页参数。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct TrashListParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 搜索关键字：匹配回收站文件名、原名与原路径。
    #[serde(default)]
    pub search: Option<String>,
    /// 排序字段：`default`（删除时间倒序）/ `name` / `size` / `deleted`。
    #[serde(default)]
    pub sort: Option<String>,
    /// 排序方向，缺省按字段默认方向。
    #[serde(default)]
    pub order: Option<crate::contract::paging::SortOrder>,
    /// 页码，从 1 开始；缺省为 1。
    #[serde(default)]
    pub page: Option<u64>,
    /// 每页条数，缺省 30，最大 200。
    #[serde(default)]
    pub page_size: Option<u64>,
}

/// `backup.restore` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct BackupRestoreParams {
    /// 备份类别。
    pub kind: BackupKind,
    /// 所属工作区短 ID；插件备份必填，主题备份为空表示全局主题。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 目标标识：插件标识或主题标识。
    pub target_id: String,
    /// 备份目录名。
    pub name: String,
}

/// `backup.delete` 请求：删除单份代码备份快照。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct BackupDeleteParams {
    /// 备份类别。
    pub kind: BackupKind,
    /// 所属工作区短 ID；插件备份必填，主题备份为空表示全局主题。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 目标标识：插件标识或主题标识。
    pub target_id: String,
    /// 备份目录名。
    pub name: String,
}

/// `backup.cleanup` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct BackupCleanupParams {
    /// 备份类别。
    pub kind: BackupKind,
    /// 所属工作区短 ID；插件备份必填，主题备份为空表示全局主题。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 目标标识：插件标识或主题标识。
    pub target_id: String,
    /// 保留最近条数；不传表示不按条数清理。
    #[serde(default)]
    pub keep_count: Option<u32>,
    /// 清理早于指定天数的备份；不传表示不按天数清理。
    #[serde(default)]
    pub older_than_days: Option<u32>,
}

/// `preset.save` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PresetSaveParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 完整预设输入；`preset_id` 为空表示新建。
    pub preset: PresetInput,
}

/// `preset.detail` / `preset.delete` / `preset.close` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PresetTargetParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标预设短 ID。
    pub preset_id: PresetId,
}

/// `preset.run` 请求：按目标模式运行分屏预设；缺省使用保存的模式。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct PresetRunParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标预设短 ID。
    pub preset_id: PresetId,
    /// 目标运行模式；缺省使用保存的模式，wallpaper 走全局槽位轮转。
    #[serde(default)]
    pub mode: Option<PluginMode>,
}

/// `preset.reopen_slot` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PresetSlotParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标预设短 ID。
    pub preset_id: PresetId,
    /// 槽位内插件标识。
    pub plugin_id: PluginId,
}

/// `dock.save` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct DockSaveParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 插件坞配置。
    pub dock: DockConfig,
}

/// `permission.list_entries` 请求：按工作区相对路径浏览授权文件树。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PermissionPathParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 相对工作区根的目录路径；缺省或空串表示根目录。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
}

/// `trash.soft_delete` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct TrashSoftDeleteParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 要删除的工作区相对路径。
    pub path: String,
}

/// `trash.restore` / `trash.purge` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct TrashEntryParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 回收站内的实际文件名。
    pub trash_name: String,
}

/// 日志筛选条件：查询、导出与清理共用同一套筛选字段。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct LogFilter {
    /// 日志类型：system / startup / usage；缺省表示全部。
    #[serde(default)]
    #[ts(optional)]
    pub log_type: Option<String>,
    /// 日志级别过滤；空表示不过滤。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<String>,
    /// 关联工作区短 ID；缺省表示全部。
    #[serde(default)]
    #[ts(optional)]
    pub workspace_id: Option<String>,
    /// 关联插件标识；缺省表示全部。
    #[serde(default)]
    #[ts(optional)]
    pub plugin_id: Option<String>,
    /// 日志分区：core / window / web / plugin；缺省表示全部。
    #[serde(default)]
    #[ts(optional)]
    pub partition: Option<String>,
    /// 插件来源标识；缺省表示全部。
    #[serde(default)]
    #[ts(optional)]
    pub source: Option<String>,
    /// 插件名字模糊搜索（匹配 plugin_id 与消息文本）。
    #[serde(default)]
    #[ts(optional)]
    pub plugin_search: Option<String>,
    /// 起始日期（YYYY-MM-DD）；缺省不限制。
    #[serde(default)]
    #[ts(optional)]
    pub from_date: Option<String>,
    /// 结束日期（YYYY-MM-DD）；缺省不限制。
    #[serde(default)]
    #[ts(optional)]
    pub to_date: Option<String>,
}

/// `log.list` 请求：筛选条件加页码与每页条数。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct LogListParams {
    /// 日志筛选条件；全部字段为空表示不过滤。
    #[serde(default)]
    pub filter: LogFilter,
    /// 页码，从 1 开始。
    #[serde(default)]
    #[ts(optional)]
    pub page: Option<u64>,
    /// 每页条数，默认 30，最大 1000。
    #[serde(default)]
    #[ts(optional)]
    pub page_size: Option<u64>,
}

/// `log.open_dir` 的目标目录。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum LogDirTarget {
    /// 日志存储根目录 `~/.cogx_global/logs/`。
    #[default]
    Root,
    /// 日志导出目录 `~/.cogx_global/logs/exports/`。
    Exports,
}

/// `log.open_dir` 请求：打开日志根目录或导出目录。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[serde(default)]
#[ts(export, optional_fields)]
pub struct LogOpenDirParams {
    /// 目标目录；缺省打开日志根目录。
    #[serde(default)]
    pub target: Option<LogDirTarget>,
}

/// `log.export` 请求：筛选条件。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct LogExportParams {
    /// 日志筛选条件；全部字段为空表示导出全部日志。
    #[serde(default)]
    pub filter: LogFilter,
}

/// `log.cleanup` 请求：与查询、导出共用同一套筛选条件，按匹配结果逐条清理。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct LogCleanupParams {
    /// 日志筛选条件；全部字段为空表示清理全部日志。
    #[serde(default)]
    pub filter: LogFilter,
}

/// `cache.clean` 请求。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct CacheCleanParams {
    /// 要清理的暂存会话编号列表。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub staging_ids: Vec<String>,
    /// 为 `true` 时清空整个缓存目录。
    #[serde(default, skip_serializing_if = "is_false")]
    pub clear_all: bool,
    /// 为 `true` 时清理程序启动器扫描缓存（含图标与内存扫描结果）。
    #[serde(default, skip_serializing_if = "is_false")]
    pub clear_launchers: bool,
}
