//! 工作区插件管理：统一导出唤醒参数定义，列表/状态、唤醒、配置管理与克隆删除拆分子模块。

use cogx_core::contract::PluginMode;
use cogx_core::contract::PresetId;

mod admin;
mod backup;
mod list;
mod wake;

/// 统一唤醒参数：强制形态、承载窗口、预设归属与失败是否弹窗。
#[derive(Debug, Clone, Default)]
pub(crate) struct WakeOptions {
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
}
