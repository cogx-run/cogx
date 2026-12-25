// 对话框与弹窗回调的宿主 API 请求参数：字段与 wire 方法一一对应。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::PluginFaultAction;
use crate::contract::identifiers::PluginId;
use crate::contract::identifiers::WorkspaceId;

/// `dialog.pick_directory` 请求。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[serde(default)]
#[ts(export, optional_fields)]
pub struct DialogPickDirectoryParams {
    /// 选择器标题。
    pub title: Option<String>,
}

/// `dialog.pick_files` 请求。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[serde(default)]
#[ts(export, optional_fields)]
pub struct DialogPickFilesParams {
    /// 选择器标题。
    pub title: Option<String>,
    /// 扩展名过滤列表，例如 `["zip", "html"]`；缺省不限制类型。
    pub extensions: Option<Vec<String>>,
}

/// `dialog.native_alert` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct DialogNativeAlertParams {
    /// 提示标题；缺省为 CogX。
    #[serde(default)]
    pub title: Option<String>,
    /// 提示正文。
    pub message: String,
    /// 提示级别：info / warning / error。
    #[serde(default)]
    pub level: Option<String>,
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

/// `dialog.confirm_respond` 请求：请求编号与用户选择。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct DialogConfirmRespondParams {
    /// 确认窗请求编号。
    pub request_id: String,
    /// 用户是否确认。
    pub confirmed: bool,
}

/// `dialog.fault_resolve` 请求：故障编号与处理动作。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct DialogFaultResolveParams {
    /// 故障弹窗编号。
    pub fault_id: String,
    /// 处理动作：重启、终止或按误报忽略。
    pub action: PluginFaultAction,
}

/// `dialog.permission_open_center` 请求：目标工作区与插件。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct DialogPermissionOpenCenterParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
}
