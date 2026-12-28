//! 壁纸镜像契约：工作区显示器配置、显示器视图与列表结果。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 壁纸镜像默认整体缩放比例（百分比）。
pub const DEFAULT_WALLPAPER_SCALE_PERCENT: u32 = 100;
/// 壁纸镜像允许的最小缩放比例（百分比）。
pub const MIN_WALLPAPER_SCALE_PERCENT: u32 = 25;
/// 壁纸镜像允许的最大缩放比例（百分比）。
pub const MAX_WALLPAPER_SCALE_PERCENT: u32 = 400;

/// 单个显示器的壁纸镜像配置：保存在工作区偏好里，同一显示器全局只属于一个工作区。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WallpaperDisplayConfig {
    /// 显示器短 ID。
    pub display_id: String,
    /// 选中的插件标识 `<来源>.<插件名>`；为空表示未选择。
    pub plugin_id: String,
    /// 整体缩放比例（百分比，100 为原始尺寸）。
    pub scale_percent: u32,
    /// 是否应在 CogX 启动时恢复为运行状态。
    pub running: bool,
}

impl Default for WallpaperDisplayConfig {
    fn default() -> Self {
        Self {
            display_id: String::new(),
            plugin_id: String::new(),
            scale_percent: DEFAULT_WALLPAPER_SCALE_PERCENT,
            running: false,
        }
    }
}

/// 平台无关的显示器信息：由平台层枚举后交给 Core 合并配置。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WallpaperMonitor {
    /// 显示器短 ID。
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

/// 壁纸镜像页面里单个显示器的完整视图：显示器信息、当前工作区配置与运行归属。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WallpaperDisplayView {
    /// 显示器短 ID。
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
    /// 当前工作区在该显示器选择的插件；未选择为空。
    pub plugin_id: Option<String>,
    /// 当前工作区在该显示器设置的缩放比例（默认 100）。
    pub scale_percent: u32,
    /// 该显示器当前是否有壁纸镜像正在运行。
    pub running: bool,
    /// 当前实际以壁纸镜像运行在该显示器的插件标识；未运行时为空。
    pub running_plugin_id: Option<String>,
    /// 当前占用该显示器的工作区短 ID；当前工作区无配置且其他工作区占用时填写。
    pub owner_workspace_id: Option<String>,
    /// 当前占用该显示器的工作区名称。
    pub owner_workspace_name: Option<String>,
}

/// `wallpaper.list` / `wallpaper.set` / `wallpaper.start` / `wallpaper.stop` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WallpaperListResult {
    /// 按主显示器优先与位置排序的显示器列表。
    pub displays: Vec<WallpaperDisplayView>,
}
