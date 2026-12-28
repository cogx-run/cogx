//! 壁纸镜像宿主 API 请求参数：显示器列表、配置保存与启停。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::contract::identifiers::WorkspaceId;

/// `wallpaper.list` 请求：读取工作区视角下的显示器与壁纸镜像状态。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WallpaperListParams {
    /// 当前工作区短 ID。
    pub workspace_id: WorkspaceId,
}

/// `wallpaper.set` 请求：修改指定显示器的壁纸镜像插件与缩放比例，未传字段保持不变。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct WallpaperSetParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 显示器短 ID。
    pub display_id: String,
    /// 插件标识；空字符串表示清空选择，不传表示保持不变。
    #[serde(default)]
    pub plugin_id: Option<String>,
    /// 整体缩放比例（百分比，25–400）；不传表示保持不变。
    #[serde(default)]
    pub scale_percent: Option<u32>,
}

/// `wallpaper.start` / `wallpaper.stop` 请求：对指定显示器启停壁纸镜像。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WallpaperTargetParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 显示器短 ID。
    pub display_id: String,
}
