//! 系统托盘：常驻图标、工作区切换、Solo 挂件显示/隐藏与穿透恢复。
//!
//! 子模块：`model`（菜单模型与标识解析）、`menu`（菜单构建与刷新）、`actions`（动作执行）。

mod actions;
mod menu;
mod model;

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests;

pub use menu::create_tray;
pub use menu::menu_fingerprint;
pub use menu::refresh_menu;
