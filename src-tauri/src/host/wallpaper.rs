// 宿主壁纸模式 API：全局显示器槽位、目标保存、指定显示器启停与快捷轮转启动。

use std::sync::Arc;

use cogx_core::CogxError;
use cogx_core::contract::WallpaperDisplayParams;
use cogx_core::contract::WallpaperListParams;
use cogx_core::contract::WallpaperListResult;
use cogx_core::contract::WallpaperSetParams;
use cogx_core::contract::WallpaperStartTargetParams;
use serde_json::Value;

use super::parse_params;
use super::result_value;
use crate::state::ServerState;

/// 读取全局显示器槽位列表：枚举当前显示器并交给 Core 合并配置与运行状态。
pub(super) async fn handle_wallpaper_list(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let _parsed: WallpaperListParams = parse_params(params, "wallpaper.list")?;
    let result = list_result(state).await?;
    result_value(result)
}

/// 保存指定显示器槽位目标；更换或清空时停止当前壁纸；返回最新槽位列表。
pub(super) async fn handle_wallpaper_set(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WallpaperSetParams = parse_params(params, "wallpaper.set")?;
    let monitors = crate::platform::display::list_monitors(state.app_handle.as_ref());
    if !monitors
        .iter()
        .any(|item| item.display_id == parsed.display_id)
    {
        return Err(CogxError::not_found("display is unavailable").into());
    }
    let display_id = parsed.display_id;
    let target = parsed.target;
    state
        .core
        .call(move |core| core.set_wallpaper_slot(&display_id, target))
        .await??;
    let result = list_result_with(state, monitors).await?;
    result_value(result)
}

/// 在指定显示器启动已选中的壁纸目标。
pub(super) async fn handle_wallpaper_start(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WallpaperDisplayParams = parse_params(params, "wallpaper.start")?;
    let monitors = crate::platform::display::list_monitors(state.app_handle.as_ref());
    if !monitors
        .iter()
        .any(|item| item.display_id == parsed.display_id)
    {
        return Err(CogxError::not_found("display is unavailable").into());
    }
    let display_id = parsed.display_id;
    state
        .core
        .call(move |core| core.start_wallpaper_slot(&display_id))
        .await??;
    let result = list_result_with(state, monitors).await?;
    result_value(result)
}

/// 停止指定显示器的壁纸，保留槽位选择；返回最新槽位列表。
pub(super) async fn handle_wallpaper_stop(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WallpaperDisplayParams = parse_params(params, "wallpaper.stop")?;
    let display_id = parsed.display_id;
    state
        .core
        .call(move |core| core.stop_wallpaper_slot(&display_id))
        .await??;
    let result = list_result(state).await?;
    result_value(result)
}

/// 快捷入口：按显示器槽位序号轮转，以壁纸模式启动插件或场景预设。
pub(super) async fn handle_wallpaper_start_target(
    state: &Arc<ServerState>,
    params: Value,
) -> anyhow::Result<Value> {
    let parsed: WallpaperStartTargetParams = parse_params(params, "wallpaper.start_target")?;
    let monitors = crate::platform::display::list_monitors(state.app_handle.as_ref());
    let workspace_id = parsed.workspace_id;
    let kind = parsed.kind;
    let target_id = parsed.target_id;
    let monitors_for_core = monitors.clone();
    state
        .core
        .call(move |core| {
            core.start_wallpaper_target(&workspace_id, kind, &target_id, &monitors_for_core)
        })
        .await??;
    let result = list_result_with(state, monitors).await?;
    result_value(result)
}

// 读取当前显示器并交给 Core 合并槽位配置与运行状态。
async fn list_result(state: &Arc<ServerState>) -> anyhow::Result<WallpaperListResult> {
    let monitors = crate::platform::display::list_monitors(state.app_handle.as_ref());
    list_result_with(state, monitors).await
}

// 使用已枚举的显示器列表组装槽位视图，避免同一次请求重复枚举显示器。
async fn list_result_with(
    state: &Arc<ServerState>,
    monitors: Vec<cogx_core::contract::WallpaperMonitor>,
) -> anyhow::Result<WallpaperListResult> {
    let result = state
        .core
        .call(move |core| core.wallpaper_slots(&monitors))
        .await?;
    Ok(result)
}
