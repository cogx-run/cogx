//! 壁纸模式宿主 API 请求参数：全局槽位列表、目标保存、指定显示器启停与快捷轮转启动。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::contract::identifiers::WorkspaceId;
use crate::contract::wallpaper::WallpaperSlotTarget;
use crate::contract::wallpaper::WallpaperTargetKind;

/// `wallpaper.list` 请求：读取全局显示器槽位列表（无参数）。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WallpaperListParams {}

/// `wallpaper.set` 请求：修改指定显示器槽位的目标；未传 target 表示清空选择。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct WallpaperSetParams {
    /// 显示器稳定标识。
    pub display_id: String,
    /// 槽位目标；不传或 null 表示清空选择。
    #[serde(default)]
    pub target: Option<WallpaperSlotTarget>,
}

/// `wallpaper.start` / `wallpaper.stop` 请求：对指定显示器启停壁纸。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WallpaperDisplayParams {
    /// 显示器稳定标识。
    pub display_id: String,
}

/// `wallpaper.start_target` 请求：按槽位序号轮转，以壁纸模式启动插件或场景预设。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WallpaperStartTargetParams {
    /// 目标所属工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 目标类型：插件或场景预设。
    pub kind: WallpaperTargetKind,
    /// 插件标识或场景预设短 ID。
    pub target_id: String,
}
