//! Host API 请求参数 DTO：由 ts-rs 导出到前端共享类型。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::config::PluginConfig;
use crate::contract::control::ExitMode;
use crate::contract::control::StartupMode;
use crate::contract::dock::DockConfig;
use crate::contract::identifiers::PluginId;
use crate::contract::identifiers::PluginMode;
use crate::contract::identifiers::SourceId;
use crate::contract::identifiers::WorkspaceId;
use crate::contract::preset::PresetId;
use crate::contract::preset::PresetInput;
use crate::contract::workspace::ExternalEditor;

/// `workspace.create` 请求：登记新工作区目录。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceCreateParams {
    /// 工作区目录路径。
    pub path: String,
    /// 用户可见名称；缺省取目录名。
    #[serde(default)]
    pub name: Option<String>,
    /// 是否随 CogX 启动自动打开。
    #[serde(default)]
    pub open_on_startup: bool,
}

/// 只携带工作区短 ID 的请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceIdParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
}

/// `workspace.move` / `workspace.relocate` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspacePathParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 新目录路径。
    pub path: String,
}

/// `workspace.reorder` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceReorderParams {
    /// 新的工作区顺序。
    pub workspace_ids: Vec<WorkspaceId>,
}

/// `workspace.set` 请求：只更新传入的字段。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceUpdateParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 新的显示名；不传表示不改。
    #[serde(default)]
    pub name: Option<String>,
    /// 是否随 CogX 启动自动打开；不传表示不改。
    #[serde(default)]
    pub open_on_startup: Option<bool>,
    /// 升级或重新导入时是否清空授权；不传表示不改。
    #[serde(default)]
    pub clear_auth_on_update: Option<bool>,
    /// 外部编辑器；不传表示不改。
    #[serde(default)]
    pub external_editor: Option<ExternalEditor>,
}

/// `data.cleanup` 的清理目标。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WorkspaceCleanupTarget {
    /// 重置插件配置为默认值。
    Config,
    /// 删除插件数据空间。
    Storage,
    /// 清除插件授权。
    Auth,
    /// 清理工作区全部残留数据与授权。
    All,
}

/// `data.cleanup` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkspaceCleanupParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识；`target=all` 时忽略。
    #[serde(default)]
    pub plugin_id: Option<PluginId>,
    /// 清理目标。
    pub target: WorkspaceCleanupTarget,
}

/// `plugin.set` 请求：只处理传入的可选字段，未传字段保持不变。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginUpdateParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 是否收藏；不传表示不改。
    #[serde(default)]
    pub favorited: Option<bool>,
    /// 是否启用；不传表示不改。
    #[serde(default)]
    pub enabled: Option<bool>,
    /// 是否开启源码变化自动重载；不传表示不改。
    #[serde(default)]
    pub auto_reload: Option<bool>,
    /// 导航栏用户覆盖值；不传表示不改。
    #[serde(default)]
    pub navbar: Option<bool>,
    /// 是否随工作区启动自动打开；不传表示不改。
    #[serde(default)]
    pub open_with_workspace: Option<bool>,
    /// 默认运行形态；不传表示不改。
    #[serde(default)]
    pub default_mode: Option<PluginMode>,
    /// 为 `true` 时清空默认形态覆盖。
    #[serde(default)]
    pub clear_default_mode: Option<bool>,
}

/// 只携带工作区与插件标识的请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginScopedParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
}

/// `plugin.clone` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginCloneParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 源插件标识。
    pub plugin_id: PluginId,
    /// 是否连同存储数据一起复制；默认不复制。
    #[serde(default)]
    pub copy_data: bool,
}

/// `plugin.runtime.window.switch_mode` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginRuntimeWindowModeParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 目标运行形态。
    pub mode: PluginMode,
}

/// `plugin.runtime.window.devtools` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginRuntimeWindowDevtoolsParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 是否打开开发者工具。
    pub open: bool,
}

/// `plugin.import.prepare` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginImportPrepareParams {
    /// 上传暂存会话编号。
    pub staging_id: String,
}

/// `plugin.import.commit` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginImportCommitParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 要导入的暂存会话编号列表。
    pub staging_ids: Vec<String>,
}

/// `plugin.import.clipboard` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginImportClipboardParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 剪贴板 HTML 原文。
    pub html: String,
    /// 可选来源名称。
    #[serde(default)]
    pub name: Option<String>,
}

/// `plugin.config.set` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginConfigSetParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 用户配置值。
    pub config: PluginConfig,
}

/// 区分背景色字段的三种状态：缺省不修改、`null` 清空、字符串设置。
fn deserialize_nullable_string<'de, D>(deserializer: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer).map(Some)
}

/// `plugin.runtime.window.set` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginWindowUpdateParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 是否置顶。
    #[serde(default)]
    pub always_on_top: Option<bool>,
    /// 是否鼠标穿透。
    #[serde(default)]
    pub click_through: Option<bool>,
    /// 是否无边框。
    #[serde(default)]
    pub frame: Option<bool>,
    /// 窗口背景透明度 0.1–1.0。
    #[serde(default)]
    pub opacity: Option<f64>,
    /// 窗口背景色 `#RRGGBB`；传 `null` 清空。
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    pub background_color: Option<Option<String>>,
}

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

/// `permission.set` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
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
    /// 存储配额 MB；不传表示不改。
    #[serde(default)]
    pub quota_mb: Option<u64>,
}

/// `dialog.notify_ack` 的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NotifyAckAction {
    /// 用户点击通知。
    Click,
    /// 用户关闭通知。
    Dismiss,
}

/// `dialog.notify_ack` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct NotifyAckParams {
    /// 通知编号。
    pub notification_id: String,
    /// 点击或关闭。
    pub action: NotifyAckAction,
}

/// `settings.set` 请求：未提供的字段保持不变；`network_proxy` 传 `null` 清除代理。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct SettingsSetParams {
    /// 启动模式；不传表示不改。
    #[serde(default)]
    pub startup_mode: Option<StartupMode>,
    /// 随启动批量拉起开关；不传表示不改。
    #[serde(default)]
    pub batch_startup_enabled: Option<bool>,
    /// 退出偏好；不传表示不改。
    #[serde(default)]
    pub exit_mode: Option<ExitMode>,
    /// 网络代理地址；不传表示不改，传 `null` 清除。
    #[serde(default, deserialize_with = "deserialize_nullable_string")]
    pub network_proxy: Option<Option<String>>,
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

/// `backup.list` 请求。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct BackupListParams {
    /// 目标工作区短 ID；缺省表示全部工作区。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 目标插件标识；缺省表示全部插件。
    #[serde(default)]
    pub plugin_id: Option<PluginId>,
}

/// `backup.restore` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct BackupRestoreParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 备份目录名。
    pub name: String,
}

/// `backup.cleanup` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct BackupCleanupParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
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
    #[serde(default)]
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
    pub log_type: Option<String>,
    /// 日志级别过滤；空表示不过滤。
    #[serde(default)]
    pub levels: Vec<String>,
    /// 关联工作区短 ID；缺省表示全部。
    #[serde(default)]
    pub workspace_id: Option<String>,
    /// 关联插件标识；缺省表示全部。
    #[serde(default)]
    pub plugin_id: Option<String>,
    /// 页码，从 1 开始。
    #[serde(default)]
    pub page: Option<u64>,
    /// 每页条数，默认 200，最大 1000。
    #[serde(default)]
    pub page_size: Option<u64>,
}

/// `log.export` 请求：筛选条件。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct LogExportParams {
    /// 日志类型；缺省表示全部。
    #[serde(default)]
    pub log_type: Option<String>,
    /// 日志级别过滤；空表示不过滤。
    #[serde(default)]
    pub levels: Vec<String>,
    /// 关联工作区短 ID；缺省表示全部。
    #[serde(default)]
    pub workspace_id: Option<String>,
    /// 关联插件标识；缺省表示全部。
    #[serde(default)]
    pub plugin_id: Option<String>,
}

/// `log.cleanup` 请求：日志类型与日期范围。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct LogCleanupParams {
    /// 日志类型；缺省表示全部。
    #[serde(default)]
    pub log_type: Option<String>,
    /// 删除早于该日期（YYYY-MM-DD）的日志。
    #[serde(default)]
    pub before_date: Option<String>,
    /// 删除起始日期（YYYY-MM-DD）。
    #[serde(default)]
    pub from_date: Option<String>,
    /// 删除结束日期（YYYY-MM-DD）。
    #[serde(default)]
    pub to_date: Option<String>,
}

/// `cache.clean` 请求。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct CacheCleanParams {
    /// 要清理的暂存会话编号列表。
    #[serde(default)]
    pub staging_ids: Vec<String>,
    /// 为 `true` 时清空整个缓存目录。
    #[serde(default)]
    pub clear_all: bool,
}
