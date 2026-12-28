// 其他资源请求参数：权限、弹窗、设置、系统、挂载源、备份、预设、程序坞、回收站、日志与缓存。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::control::ExitMode;
use crate::contract::control::StartupMode;
use crate::contract::dock::DockConfig;
use crate::contract::host::BackupKind;
use crate::contract::identifiers::PluginId;
use crate::contract::identifiers::SourceId;
use crate::contract::identifiers::WorkspaceId;
use crate::contract::preset::PresetId;
use crate::contract::preset::PresetInput;

use super::deserialize_nullable_string;
use super::is_false;

/// `permission.set` 的网络权限补丁。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PermissionNetworkPatch {
    /// 主机名。
    pub host: String,
    /// 是否放行。
    pub allowed: bool,
}

/// `permission.set` 的工作区权限补丁。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PermissionWorkspacePatch {
    /// 读或写。
    pub access: String,
    /// 目录相对路径。
    pub path: String,
    /// 是否放行。
    pub allowed: bool,
}

/// `permission.set` 的 CSP 放宽项补丁。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct PermissionCspPatch {
    /// 外部静态资源是否放行；不传表示不改。
    #[serde(default, rename = "static")]
    #[ts(rename = "static")]
    pub static_assets: Option<bool>,
}

/// `permission.set` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct PermissionUpdateParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 网络权限变更；不传表示不改。
    #[serde(default)]
    pub network: Option<PermissionNetworkPatch>,
    /// 工作区目录权限变更；不传表示不改。
    #[serde(default)]
    pub workspace: Option<PermissionWorkspacePatch>,
    /// CSP 放宽项变更；不传表示不改。
    #[serde(default)]
    pub csp: Option<PermissionCspPatch>,
    /// 存储配额 MB；不传表示不改。
    #[serde(default)]
    pub quota_mb: Option<u64>,
}

/// `settings.set` 请求：未提供的字段保持不变；`network_proxy` 传 `null` 清除代理。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct SettingsSetParams {
    /// 启动模式；不传表示不改。
    #[serde(default)]
    pub startup_mode: Option<StartupMode>,
    /// 退出偏好；不传表示不改。
    #[serde(default)]
    pub exit_mode: Option<ExitMode>,
    /// 网络代理地址；不传表示不改，传 `null` 清除。
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    pub network_proxy: Option<Option<String>>,
    /// 开发者模式开关；不传表示不改。
    #[serde(default)]
    pub developer_mode: Option<bool>,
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

/// `source.mount.register` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct SourceMountRegisterParams {
    /// 本地目录路径。
    pub path: String,
}

/// `source.mount.rescan` / `source.mount.remove` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct SourceMountIdParams {
    /// 挂载源标识。
    pub source_id: SourceId,
}

/// `source.mount.rename` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct SourceMountRenameParams {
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
    /// 每页条数，默认 50，最大 200。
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
    /// 每页条数，默认 50，最大 200。
    #[serde(default)]
    #[ts(optional)]
    pub page_size: Option<u64>,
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

/// `preset.set` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PresetSetParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 完整预设输入；`preset_id` 为空表示新建。
    pub preset: PresetInput,
}

/// `preset.detail` / `preset.delete` / `preset.open` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PresetTargetParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标预设短 ID。
    pub preset_id: PresetId,
}

/// `preset.run_mode` 请求：按临时 dock / solo 模式运行场景预设。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PresetRunModeParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标预设短 ID。
    pub preset_id: PresetId,
    /// 目标运行模式；wallpaper 走全局槽位轮转。
    pub mode: crate::contract::identifiers::PluginMode,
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

/// `dock.set` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct DockSetParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 程序坞配置。
    pub dock: DockConfig,
}

/// `permission.list_dirs` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PermissionListDirsParams {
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

/// `log.list` 请求：筛选条件加页码与每页条数。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct LogListParams {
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
    /// 页码，从 1 开始。
    #[serde(default)]
    #[ts(optional)]
    pub page: Option<u64>,
    /// 每页条数，默认 200，最大 1000。
    #[serde(default)]
    #[ts(optional)]
    pub page_size: Option<u64>,
}

/// `log.export` 请求：筛选条件。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct LogExportParams {
    /// 日志类型；缺省表示全部。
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
    /// 日志分区；缺省表示全部。
    #[serde(default)]
    #[ts(optional)]
    pub partition: Option<String>,
    /// 插件来源标识；缺省表示全部。
    #[serde(default)]
    #[ts(optional)]
    pub source: Option<String>,
    /// 插件名字模糊搜索。
    #[serde(default)]
    #[ts(optional)]
    pub plugin_search: Option<String>,
    /// 起始日期（YYYY-MM-DD）。
    #[serde(default)]
    #[ts(optional)]
    pub from_date: Option<String>,
    /// 结束日期（YYYY-MM-DD）。
    #[serde(default)]
    #[ts(optional)]
    pub to_date: Option<String>,
}

/// `log.cleanup` 请求：与查询/导出相同的完整筛选条件，按匹配结果逐条清理。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct LogCleanupParams {
    /// 日志类型；缺省表示全部。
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
    /// 日志分区；缺省表示全部。
    #[serde(default)]
    #[ts(optional)]
    pub partition: Option<String>,
    /// 插件来源标识；缺省表示全部。
    #[serde(default)]
    #[ts(optional)]
    pub source: Option<String>,
    /// 插件名字模糊搜索。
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
}
