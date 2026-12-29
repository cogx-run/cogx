//! 工作区运行时与管理操作：生命周期、插件管理、预设/程序坞、故障处理与视图拼装子模块。

mod data;
mod dock;
mod fault;
mod import_ops;
mod lifecycle;
mod plugins;
mod preset_reopen;
mod presets;
mod restart;
mod running;
mod running_view;
mod runtime;
mod tabs;
mod view;
mod window_state;

pub use data::DataReportSnapshot;
pub use data::ResidualReportSnapshot;
pub use data::build_data_report;
pub use data::build_residual_report;
pub use plugins::WakeOptions;
pub use preset_reopen::PresetReopenStep;
pub(crate) use presets::preset_batch_items;
pub use runtime::PluginTarget;
pub use runtime::WorkspaceRuntime;
