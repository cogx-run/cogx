//! 工作区运行时与管理操作：生命周期、插件管理、预设/程序坞、故障处理与视图拼装子模块。

mod dock;
mod fault;
mod lifecycle;
mod plugins;
mod presets;
mod restart;
mod running;
mod runtime;
mod view;
mod window_state;

pub(crate) use plugins::WakeOptions;
pub use runtime::WorkspaceRuntime;
