// 宿主壁纸镜像 API：显示器列表、配置保存与独立启停，返回最新显示器视图。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::WallpaperListParams;
use cogx_core::contract::WallpaperListResult;
use cogx_core::contract::WallpaperSetParams;
use cogx_core::contract::WallpaperTargetParams;
use cogx_core::contract::WorkspaceId;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 列出当前显示器及当前工作区的壁纸镜像配置与运行状态。
pub(super) async fn handle_wallpaper_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WallpaperListParams = parse_params(params, "wallpaper.list")?;
    let result = list_result(state, &parsed.workspace_id).await?;
    result_value(result)
}

/// 保存显示器配置：插件与缩放比例修改后立即落盘；返回最新显示器视图。
pub(super) async fn handle_wallpaper_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WallpaperSetParams = parse_params(params, "wallpaper.set")?;
    let workspace_id = parsed.workspace_id.clone();
    let display_id = parsed.display_id;
    let plugin_id = parsed.plugin_id;
    let scale_percent = parsed.scale_percent;
    state
        .core
        .call(move |core| {
            core.set_wallpaper_config(
                &workspace_id,
                &display_id,
                plugin_id.as_deref(),
                scale_percent,
            )
        })
        .await??;
    let result = list_result(state, &parsed.workspace_id).await?;
    result_value(result)
}

/// 在指定显示器启动壁纸镜像；显示器不存在时返回 NOT_FOUND。
pub(super) async fn handle_wallpaper_start(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WallpaperTargetParams = parse_params(params, "wallpaper.start")?;
    let monitors = crate::platform::display::list_monitors(state.app_handle.as_ref());
    if !monitors
        .iter()
        .any(|item| item.display_id == parsed.display_id)
    {
        return Err(CogxError::not_found("display is unavailable").into());
    }
    let workspace_id = parsed.workspace_id.clone();
    let display_id = parsed.display_id;
    state
        .core
        .call(move |core| core.start_wallpaper(&workspace_id, &display_id))
        .await??;
    let result = list_result_with(state, &parsed.workspace_id, monitors).await?;
    result_value(result)
}

/// 停止指定显示器的壁纸镜像；返回最新显示器视图。
pub(super) async fn handle_wallpaper_stop(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WallpaperTargetParams = parse_params(params, "wallpaper.stop")?;
    let display_id = parsed.display_id;
    state
        .core
        .call(move |core| core.stop_wallpaper(&display_id))
        .await??;
    let result = list_result(state, &parsed.workspace_id).await?;
    result_value(result)
}

// 读取当前显示器并交给 Core 合并配置与运行状态。
async fn list_result(
    state: &Arc<ServerState>,
    workspace_id: &WorkspaceId,
) -> anyhow::Result<WallpaperListResult> {
    let monitors = crate::platform::display::list_monitors(state.app_handle.as_ref());
    list_result_with(state, workspace_id, monitors).await
}

// 使用已枚举的显示器列表合并配置与运行状态，避免同一次请求重复枚举显示器。
async fn list_result_with(
    state: &Arc<ServerState>,
    workspace_id: &WorkspaceId,
    monitors: Vec<cogx_core::contract::WallpaperMonitor>,
) -> anyhow::Result<WallpaperListResult> {
    let workspace_id = workspace_id.clone();
    let displays = state
        .core
        .call(move |core| core.wallpaper_displays(&workspace_id, &monitors))
        .await??;
    Ok(WallpaperListResult { displays })
}
