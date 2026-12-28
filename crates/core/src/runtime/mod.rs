//! Core 运行时：领域状态、规则与平台无关的编排。
//!
//! `CoreRuntime` 是 Core 对外提供能力的唯一入口；窗口、平台与投递副作用通过 [`ports`] 隔离，
//! Web 服务层只负责协议、连接、事件投递与资源加载，不承载业务规则。

pub mod actor;
mod backup;
pub mod ports;
pub mod state;
pub mod timer;
mod wallpaper;
pub mod window_request;
pub mod workspace;

pub use actor::{CoreHandle, WeakCoreHandle};
pub use ports::{ClockPort, MetricsPort, NoopMetricsPort, NoopWindowPort, WindowPort};
pub use state::CoreRuntime;
pub use window_request::WindowRequest;
pub use workspace::WorkspaceRuntime;
