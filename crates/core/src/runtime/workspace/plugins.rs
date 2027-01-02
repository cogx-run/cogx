//! 工作区插件管理：统一导出唤醒参数定义，列表/状态、唤醒、配置管理与克隆删除拆分子模块。

use crate::contract::PluginMode;
use crate::contract::PresetId;

mod admin;
mod install;
mod interact;
mod launch;
mod list;
mod wake;

/// 统一唤醒参数：强制形态、承载窗口、预设归属与失败是否弹窗。
#[derive(Debug, Clone, Default)]
pub struct WakeOptions {
    /// 强制形态；为空按插件配置与令牌表决定。
    pub force_mode: Option<PluginMode>,
    /// 承载窗口标签覆盖；普通槽 Dock 传给主窗或独立预设窗标签。
    pub window_label_override: Option<String>,
    /// 由哪个分屏预设启动。
    pub preset_id: Option<PresetId>,
    /// 失败时是否弹宿主通知窗。
    pub notify_failure: bool,
    /// 已运行时是否聚焦当前所在位置。
    pub focus_when_running: bool,
    /// 壁纸模式目标显示器标识；仅 force_mode 为 Wallpaper 时填写。
    pub wallpaper_display_id: Option<String>,
    /// 重启时保持原承载位置（形态、预设归属与承载窗口标签）不变；原地重启使用。
    pub preserve_presentation: bool,
}
