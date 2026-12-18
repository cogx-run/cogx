//! 工作区运行时与宿主插件操作：拆分为运行时加载、宿主动作与视图拼装三个子模块。

mod ops;
mod runtime;
mod view;

pub use runtime::WorkspaceRuntime;
