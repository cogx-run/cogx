// 对话框与弹窗回调的宿主 API 请求参数：原生对话框与统一回执入口。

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

/// `dialog.resolve` 通知回执的动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum NotifyAckAction {
    /// 用户点击通知。
    Click,
    /// 用户关闭通知。
    Dismiss,
}

/// `dialog.resolve` 请求：各类宿主弹窗回调统一入口。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[ts(export)]
pub enum DialogResolveParams {
    /// 通知卡点击或关闭。
    Notify {
        /// 通知编号。
        notification_id: String,
        /// 点击或关闭。
        action: NotifyAckAction,
    },
    /// 确认窗确认或取消。
    Confirm {
        /// 确认窗请求编号。
        request_id: String,
        /// 用户是否确认。
        confirmed: bool,
    },
    /// 故障窗处理动作。
    Fault {
        /// 故障弹窗编号。
        fault_id: String,
        /// 处理动作：重启、终止或按误报忽略。
        action: PluginFaultAction,
    },
    /// 关闭独立授权弹窗。
    AuthDismiss,
    /// 从独立授权弹窗定位控制中心授权页。
    AuthOpenCenter {
        /// 目标工作区短 ID。
        workspace_id: WorkspaceId,
        /// 目标插件标识。
        plugin_id: PluginId,
    },
}
