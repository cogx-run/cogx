//! Host API 请求参数 DTO：由 ts-rs 导出到前端共享类型。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::config::PluginConfig;
use crate::contract::control::ExitMode;
use crate::contract::control::StartupMode;
use crate::contract::identifiers::PluginId;
use crate::contract::identifiers::PluginMode;
use crate::contract::identifiers::SourceId;
use crate::contract::identifiers::WorkspaceId;
use crate::contract::workspace::ExternalEditor;

/// `workspace.update` 请求：只更新传入的字段。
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

/// `plugin.update` 的可选字段补丁。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginUpdatePatch {
    /// 是否收藏。
    #[serde(default)]
    pub favorited: Option<bool>,
    /// 是否启用。
    #[serde(default)]
    pub enabled: Option<bool>,
    /// 是否开启源码变化自动重载。
    #[serde(default)]
    pub auto_reload: Option<bool>,
    /// 导航栏用户覆盖值。
    #[serde(default)]
    pub navbar: Option<bool>,
    /// 是否随工作区启动自动打开。
    #[serde(default)]
    pub open_with_workspace: Option<bool>,
    /// 默认运行形态；不传表示不改。
    #[serde(default)]
    pub default_mode: Option<PluginMode>,
    /// 为 `true` 时清空默认形态覆盖。
    #[serde(default)]
    pub clear_default_mode: Option<bool>,
}

/// `plugin.update` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginUpdateParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 要更新的字段补丁。
    pub patch: PluginUpdatePatch,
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

/// `plugin.runtime.window.update` 请求。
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

/// `permission.update` 的网络权限补丁。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PermissionNetworkPatch {
    /// 主机名。
    pub host: String,
    /// 是否放行。
    pub allowed: bool,
}

/// `permission.update` 的工作区权限补丁。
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

/// `permission.update` 请求。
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
