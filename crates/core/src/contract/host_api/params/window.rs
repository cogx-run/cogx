// 窗口相关请求参数：宿主窗口置顶与自绘缩放拖拽、插件 Solo 窗口外观与开发者工具。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::identifiers::PluginId;
use crate::contract::identifiers::WorkspaceId;

/// `window.set_always_on_top` 请求：设置当前宿主窗口是否置顶。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WindowAlwaysOnTopParams {
    /// 是否置顶。
    pub always_on_top: bool,
}

/// 窗口缩放方向：对应窗口的四边与四角。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "snake_case")]
pub enum WindowResizeDirection {
    /// 上边。
    North,
    /// 下边。
    South,
    /// 右边。
    East,
    /// 左边。
    West,
    /// 右上角。
    NorthEast,
    /// 左上角。
    NorthWest,
    /// 右下角。
    SouthEast,
    /// 左下角。
    SouthWest,
}

/// `window.start_resize_dragging` 请求：由页面自绘热区发起窗口缩放。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WindowStartResizeDraggingParams {
    /// 缩放方向。
    pub direction: WindowResizeDirection,
}

/// `plugin.window.devtools` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct PluginWindowDevtoolsParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标插件标识。
    pub plugin_id: PluginId,
    /// 是否打开开发者工具。
    pub open: bool,
}

/// `plugin.window.update` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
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
    /// 是否显示系统原生标题栏与边框。
    #[serde(default)]
    pub titlebar: Option<bool>,
    /// Webview 背景是否透明。
    #[serde(default)]
    pub transparent: Option<bool>,
    /// 是否在系统任务栏显示。
    #[serde(default)]
    pub show_in_taskbar: Option<bool>,
}
