//! 宿主与插件地址、窗口标签规则：纯字符串推导，供路由与窗口层共用。
//!
//! 所有标签只用小写字母、数字和连字符，直接可作域名标签与窗口标识。

use crate::contract::DetailKind;
use crate::contract::PluginId;
use crate::contract::PluginName;
use crate::contract::PresetId;
use crate::contract::SourceId;
use crate::contract::WorkspaceId;
use crate::identity::HOST_DOMAIN;

/// 控制中心窗口标签，固定为 `control`。
pub const CONTROL_WINDOW_LABEL: &str = "control";

/// 各窗口标签前缀：与下面的生成函数保持一致，宿主层按前缀识别窗口类型。
pub const WORKSPACE_LABEL_PREFIX: &str = "workspace-";
pub const SOLO_LABEL_PREFIX: &str = "solo-";
pub const WEBLET_LABEL_PREFIX: &str = "weblet-";
pub const WALLPAPER_LABEL_PREFIX: &str = "wallpaper-";
pub const DOCK_LABEL_PREFIX: &str = "dock-";
pub const PRESET_LABEL_PREFIX: &str = "preset-";
pub const FILE_PREVIEW_LABEL_PREFIX: &str = "file-";
pub const DETAIL_LABEL_PREFIX: &str = "detail-";
pub const NOTIFY_LABEL_PREFIX: &str = "notify-";
pub const CONFIRM_LABEL_PREFIX: &str = "confirm-";
pub const FAULT_LABEL_PREFIX: &str = "fault-";
pub const AUTH_LABEL_PREFIX: &str = "auth-";

/// 判断窗口标签是否为工作区主窗。
pub fn is_workspace_label(label: &str) -> bool {
    label.starts_with(WORKSPACE_LABEL_PREFIX)
}

/// 判断窗口标签是否为 Weblet 窗口。
pub fn is_weblet_label(label: &str) -> bool {
    label.starts_with(WEBLET_LABEL_PREFIX)
}

/// 壁纸窗口标签：`wallpaper-<显示器短ID>`，同一显示器全局仅一个壁纸窗口。
pub fn wallpaper_window_label(display_id: &str) -> String {
    format!("{WALLPAPER_LABEL_PREFIX}{display_id}")
}

/// 判断窗口标签是否为独立 Dock 窗口。
pub fn is_dock_label(label: &str) -> bool {
    label.starts_with(DOCK_LABEL_PREFIX)
}

/// 判断窗口标签是否为独立文件预览窗口。
pub fn is_file_preview_label(label: &str) -> bool {
    label.starts_with(FILE_PREVIEW_LABEL_PREFIX)
}

/// 判断窗口标签是否为独立详情窗口。
pub fn is_detail_label(label: &str) -> bool {
    label.starts_with(DETAIL_LABEL_PREFIX)
}

/// 判断窗口标签是否为通知卡窗。
pub fn is_notify_label(label: &str) -> bool {
    label.starts_with(NOTIFY_LABEL_PREFIX)
}

/// 判断窗口标签是否为确认浮窗。
pub fn is_confirm_label(label: &str) -> bool {
    label.starts_with(CONFIRM_LABEL_PREFIX)
}

/// 判断窗口标签是否为故障弹窗。
pub fn is_fault_label(label: &str) -> bool {
    label.starts_with(FAULT_LABEL_PREFIX)
}

/// 工作区主窗标签：`workspace-<短ID>`，与 Dock 实例记录的窗口标签保持一致。
pub fn workspace_label(workspace_id: &WorkspaceId) -> String {
    format!("workspace-{}", workspace_id.as_str())
}

/// Solo 窗口标签：`solo-<工作区短ID>-<来源>-<插件名>`，只用安全字符保证跨平台可用。
///
/// 来源必须参与标签，否则同工作区同名的本地插件与挂载源插件会撞标签。
pub fn solo_window_label(workspace_id: &WorkspaceId, plugin_id: &PluginId) -> String {
    format!(
        "solo-{}-{}",
        workspace_id.as_str(),
        plugin_id.as_str().replacen('.', "-", 1)
    )
}

/// Weblet 窗口标签：`weblet-<工作区短ID>-<来源>-<插件名>`，与 capability 的 `weblet-*` 匹配。
pub fn weblet_window_label(workspace_id: &WorkspaceId, plugin_id: &PluginId) -> String {
    format!(
        "weblet-{}-{}",
        workspace_id.as_str(),
        plugin_id.as_str().replacen('.', "-", 1)
    )
}

/// 独立 Dock 窗口标签：`dock-<工作区短ID>`。
pub fn dock_window_label(workspace_id: &WorkspaceId) -> String {
    format!("dock-{}", workspace_id.as_str())
}

/// 独立分屏预设窗口标签：`preset-<工作区短ID>-<预设短ID>`。
pub fn preset_window_label(workspace_id: &WorkspaceId, preset_id: &PresetId) -> String {
    format!("preset-{}-{}", workspace_id.as_str(), preset_id.as_str())
}

/// 独立文件预览窗口标签：`file-<工作区短ID>-<路径哈希>`，同一文件只保留一个窗口。
pub fn file_preview_window_label(workspace_id: &WorkspaceId, path: &str) -> String {
    format!(
        "{FILE_PREVIEW_LABEL_PREFIX}{}-{}",
        workspace_id.as_str(),
        stable_hash_hex(path)
    )
}

/// 独立文件预览窗口加载地址：查询串携带工作区、相对路径与窗口标签。
pub fn file_preview_url(
    port: u16,
    workspace_id: &WorkspaceId,
    path: &str,
    window_label: &str,
) -> String {
    let encoded = percent_encoding::utf8_percent_encode(path, percent_encoding::NON_ALPHANUMERIC);
    format!(
        "http://{HOST_DOMAIN}:{port}/file.html?workspace={id}&path={encoded}&window_label={label}",
        id = workspace_id.as_str(),
        label = window_label,
    )
}

/// 独立详情窗口标签：`detail-<工作区短ID>-<类型>-<目标哈希>`，同一目标只保留一个窗口。
pub fn detail_window_label(
    workspace_id: &WorkspaceId,
    kind: DetailKind,
    target_id: &str,
) -> String {
    let kind_text = kind.as_str();
    format!(
        "{DETAIL_LABEL_PREFIX}{}-{}-{}",
        workspace_id.as_str(),
        kind_text,
        stable_hash_hex(&format!("{kind_text}:{target_id}"))
    )
}

/// 独立详情窗口加载地址：查询串携带工作区、类型、目标与窗口标签。
pub fn detail_window_url(
    port: u16,
    workspace_id: &WorkspaceId,
    kind: DetailKind,
    target_id: &str,
    window_label: &str,
) -> String {
    let encoded_target =
        percent_encoding::utf8_percent_encode(target_id, percent_encoding::NON_ALPHANUMERIC);
    format!(
        "http://{HOST_DOMAIN}:{port}/detail.html?workspace={id}&kind={kind_text}&target={encoded_target}&window_label={label}",
        id = workspace_id.as_str(),
        kind_text = kind.as_str(),
        label = window_label,
    )
}

// 稳定 FNV-1a 64 位哈希，输出 16 位十六进制文本作为窗口标签后缀。
fn stable_hash_hex(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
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

/// 授权提示窗标签：`auth-<短ID>-<来源>-<插件名>`，只含小写字母、数字与连字符。
pub fn auth_window_label(
    workspace_id: &WorkspaceId,
    source: &SourceId,
    plugin_name: &PluginName,
) -> String {
    format!(
        "auth-{}-{}-{}",
        workspace_id.as_str(),
        source.as_str(),
        plugin_name.as_str()
    )
}

/// 控制中心页面地址。
pub fn control_url(port: u16) -> String {
    format!("http://{HOST_DOMAIN}:{port}/index.html")
}

/// 工作区主窗页面地址：统一落在宿主域，以查询参数与窗口标签定位工作区。
pub fn workspace_url(port: u16, workspace_id: &WorkspaceId) -> String {
    format!(
        "http://{HOST_DOMAIN}:{port}/workspace.html?workspace={id}&window_label={label}",
        id = workspace_id.as_str(),
        label = workspace_label(workspace_id),
    )
}

/// Solo 窗口加载地址：插件域根路径。
pub fn solo_url(port: u16, domain: &str) -> String {
    format!("http://{domain}:{port}/")
}

/// 分屏预设壁纸窗口加载地址：宿主域 presets.html 的壁纸模式页面。
pub fn preset_wallpaper_url(
    port: u16,
    workspace_id: &WorkspaceId,
    preset_id: &PresetId,
    display_id: &str,
) -> String {
    format!(
        "http://{HOST_DOMAIN}:{port}/presets.html?workspace={id}&preset={preset}&window_label={label}&wallpaper=1",
        id = workspace_id.as_str(),
        preset = preset_id.as_str(),
        label = wallpaper_window_label(display_id),
    )
}

/// 判断显示器短 ID 是否可用作域名标签与窗口标签：非空、短小、只含小写字母数字与连字符。
pub fn is_valid_display_id(display_id: &str) -> bool {
    if display_id.is_empty() || display_id.len() > 48 {
        return false;
    }
    if display_id.starts_with('-') || display_id.ends_with('-') {
        return false;
    }
    display_id
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// 独立 Dock 窗口加载地址：统一落在宿主域的 `dock.html`。
pub fn dock_window_url(port: u16, workspace_id: &WorkspaceId) -> String {
    format!(
        "http://{HOST_DOMAIN}:{port}/dock.html?workspace={id}&window_label={label}",
        id = workspace_id.as_str(),
        label = dock_window_label(workspace_id),
    )
}

/// 独立分屏预设窗口加载地址：统一落在宿主域的 `presets.html`。
pub fn preset_window_url(port: u16, workspace_id: &WorkspaceId, preset_id: &PresetId) -> String {
    format!(
        "http://{HOST_DOMAIN}:{port}/presets.html?workspace={id}&preset={preset}&window_label={label}",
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
