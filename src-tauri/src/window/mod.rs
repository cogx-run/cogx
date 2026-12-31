//! 宿主窗口层：控制中心、工作区主窗、通知/确认浮窗与 Solo 插件窗口的统一创建、关闭与状态维护。
//!
//! 窗口只在服务启动并拿到端口后创建；各窗口域与标签规则统一在核心层 `cogx_core::address`。

mod appearance;
mod builder;
mod context;
pub(crate) mod controls;
mod detail;
mod dialog;
mod dock;
mod fault;
mod file_preview;
mod geometry;
mod host;
mod port;
mod presets;
mod request;
mod singleton;
mod solo;
mod support;
mod wallpaper;
mod weblet;

/// 所有可调整大小的独立窗口统一最小宽度（逻辑像素）。
pub(crate) const STANDALONE_WINDOW_MIN_WIDTH: f64 = 360.0;

pub(crate) use builder::DockWindowOptions;
pub(crate) use builder::HostWindowOptions;
pub(crate) use builder::build_host_window;
pub use context::WindowContext;
pub(crate) use context::spawn_core_task;
pub(crate) use fault::handle_page_load_event;
pub use fault::handle_renderer_crashed;
pub use fault::open_fault_dialog;
pub(crate) use singleton::SingletonWindowOptions;
pub(crate) use singleton::ensure_singleton_host_window;
pub use support::apply_language;
pub(crate) use support::close_window_by_label;
pub(crate) use support::current_language;
pub(crate) use support::current_port;
pub(crate) use support::focus_window;
pub(crate) use support::label;
pub(crate) use support::log_failure;

pub use host::close_workspace_window;
pub use host::ensure_control_window;
pub use host::ensure_workspace_window;
pub use request::handle_window_request;

pub use cogx_core::address::{
    CONTROL_WINDOW_LABEL, confirm_window_label, control_url, dock_window_label, dock_window_url,
    fault_window_label, notification_window_label, preset_window_label, preset_window_url,
    solo_url, solo_window_label, workspace_label, workspace_url,
};
pub use cogx_core::runtime::WindowRequest;
pub use port::TauriWindowPort;
