//! 壁纸模式契约：全局显示器槽位、槽位目标与显示器视图。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::identifiers::WorkspaceId;

/// 壁纸槽位目标类型：普通插件或分屏预设。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum WallpaperTargetKind {
    /// 普通插件（非 Weblet）。
    Plugin,
    /// 分屏预设。
    Preset,
}

/// 显示器槽位选中的目标：所属工作区、类型与标识。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WallpaperSlotTarget {
    /// 目标所属工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标类型：插件或分屏预设。
    pub kind: WallpaperTargetKind,
    /// 插件标识或多分屏预设短 ID。
    pub target_id: String,
}

/// 平台无关的显示器信息：由平台层枚举后交给 Core 合并配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WallpaperMonitor {
    /// 稳定显示器标识（不含分辨率）。
    pub display_id: String,
    /// 显示器名称。
    pub name: String,
    /// 是否主显示器。
    pub primary: bool,
    /// 物理左上角横坐标。
    pub x: i32,
    /// 物理左上角纵坐标。
    pub y: i32,
    /// 物理宽度像素。
    pub width: u32,
    /// 物理高度像素。
    pub height: u32,
    /// 缩放因子。
    pub scale_factor: f64,
}

/// 壁纸模式页面里单个显示器槽位的完整视图：序号、显示器信息、当前配置与运行状态。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WallpaperSlotView {
    /// 全局显示器序号，从 1 开始（主显示器优先，其余按坐标排序）。
    pub index: u32,
    /// 稳定显示器标识。
    pub display_id: String,
    /// 显示器名称。
    pub name: String,
    /// 是否主显示器。
    pub primary: bool,
    /// 物理左上角横坐标。
    pub x: i32,
    /// 物理左上角纵坐标。
    pub y: i32,
    /// 物理宽度像素。
    pub width: u32,
    /// 物理高度像素。
    pub height: u32,
    /// 缩放因子。
    pub scale_factor: f64,
    /// 当前槽位选中的目标；未选择为空。
    pub target: Option<WallpaperSlotTarget>,
    /// 选中目标所属工作区的显示名称。
    pub workspace_name: Option<String>,
    /// 选中目标的显示名称（插件标题或分屏预设名）。
    pub target_title: Option<String>,
    /// 该显示器当前是否有壁纸正在运行。
    pub running: bool,
}

/// `wallpaper.list` / `wallpaper.set` / `wallpaper.start` / `wallpaper.stop` / `wallpaper.start_target` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WallpaperListResult {
    /// 按序号排列的显示器槽位列表。
    pub slots: Vec<WallpaperSlotView>,
}
