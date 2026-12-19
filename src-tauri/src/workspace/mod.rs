//! 工作区运行时与管理操作：运行时加载、生命周期、插件管理、视图拼装四个子模块。

mod lifecycle;
mod plugins;
mod runtime;
mod view;

pub use runtime::WorkspaceRuntime;
