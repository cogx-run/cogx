//! 工作区运行时与管理操作：运行时加载、生命周期、插件管理、视图拼装四个子模块。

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
