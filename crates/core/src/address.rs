//! 宿主与插件地址、窗口标签规则：纯字符串推导，供路由与窗口层共用。
//!
//! 所有标签只用小写字母、数字和连字符，直接可作域名标签与窗口标识。

use crate::contract::PluginName;
use crate::contract::PresetId;
use crate::contract::WorkspaceId;
use crate::identity::HOST_DOMAIN;

/// 控制中心窗口标签，固定为 `control`。
pub const CONTROL_WINDOW_LABEL: &str = "control";

/// 工作区域域名：`<短ID>.localhost`（不含端口）。
pub fn workspace_domain(workspace_id: &WorkspaceId) -> String {
    format!("{}.localhost", workspace_id.as_str())
}

/// 工作区主窗标签：`workspace-<短ID>`，与 Dock 实例记录的窗口标签保持一致。
pub fn workspace_label(workspace_id: &WorkspaceId) -> String {
    format!("workspace-{}", workspace_id.as_str())
}

/// Solo 窗口标签：`solo-<工作区短ID>-<插件名>`，只用安全字符保证跨平台可用。
pub fn solo_window_label(workspace_id: &WorkspaceId, plugin_name: &PluginName) -> String {
    format!("solo-{}-{}", workspace_id.as_str(), plugin_name.as_str())
}

/// Weblet 窗口标签：`weblet-<工作区短ID>-<插件名>`，与 capability 的 `weblet-*` 匹配。
pub fn weblet_window_label(workspace_id: &WorkspaceId, plugin_name: &PluginName) -> String {
    format!("weblet-{}-{}", workspace_id.as_str(), plugin_name.as_str())
}

/// 独立 Dock 窗口标签：`dock-<工作区短ID>`。
pub fn dock_window_label(workspace_id: &WorkspaceId) -> String {
    format!("dock-{}", workspace_id.as_str())
}

/// 独立分屏预设窗口标签：`preset-<工作区短ID>-<预设短ID>`。
pub fn preset_window_label(workspace_id: &WorkspaceId, preset_id: &PresetId) -> String {
    format!("preset-{}-{}", workspace_id.as_str(), preset_id.as_str())
}

/// 独立 Dock 窗口域名：`dock.<短ID>.localhost`（不含端口）。
pub fn dock_domain(workspace_id: &WorkspaceId) -> String {
    format!("dock.{}.localhost", workspace_id.as_str())
}

/// 独立分屏预设窗口域名：`<p-xx>.<短ID>.localhost`（不含端口）。
pub fn preset_domain(preset_id: &PresetId, workspace_id: &WorkspaceId) -> String {
    format!("{}.{}.localhost", preset_id.as_str(), workspace_id.as_str())
}

/// 通知卡窗标签：`notify-<通知编号>`。
pub fn notification_window_label(notification_id: &str) -> String {
    format!("notify-{notification_id}")
}

/// 确认浮窗标签：`confirm-<请求编号>`。
pub fn confirm_window_label(request_id: &str) -> String {
    format!("confirm-{request_id}")
}

/// 故障弹窗标签：`fault-<故障编号>`。
pub fn fault_window_label(fault_id: &str) -> String {
    format!("fault-{fault_id}")
}

/// 控制中心页面地址。
pub fn control_url(port: u16) -> String {
    format!("http://{HOST_DOMAIN}:{port}/control.html")
}

/// 工作区主窗页面地址：落在 `<短ID>.localhost`，查询串带工作区短 ID 与窗口标签。
pub fn workspace_url(port: u16, workspace_id: &WorkspaceId) -> String {
    format!(
        "http://{domain}:{port}/workspace.html?workspace={id}&window_label={label}",
        domain = workspace_domain(workspace_id),
        id = workspace_id.as_str(),
        label = workspace_label(workspace_id),
    )
}

/// Solo 窗口加载地址：插件域根路径。
pub fn solo_url(port: u16, domain: &str) -> String {
    format!("http://{domain}:{port}/")
}

/// 独立 Dock 窗口加载地址：`dock.<短ID>.localhost` 上的 `dock.html`。
pub fn dock_window_url(port: u16, workspace_id: &WorkspaceId) -> String {
    format!(
        "http://{domain}:{port}/dock.html?workspace={id}&window_label={label}",
        domain = dock_domain(workspace_id),
        id = workspace_id.as_str(),
        label = dock_window_label(workspace_id),
    )
}

/// 独立分屏预设窗口加载地址：`<p-xx>.<短ID>.localhost` 上的 `presets.html`。
pub fn preset_window_url(port: u16, workspace_id: &WorkspaceId, preset_id: &PresetId) -> String {
    format!(
        "http://{domain}:{port}/presets.html?workspace={id}&preset={preset}&window_label={label}",
        domain = preset_domain(preset_id, workspace_id),
        id = workspace_id.as_str(),
        preset = preset_id.as_str(),
        label = preset_window_label(workspace_id, preset_id),
    )
}

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;
