//! Core 运行时：领域状态、规则与平台无关的编排。
//!
//! `CoreRuntime` 是 Core 对外提供能力的唯一入口；窗口与平台副作用通过 [`ports::WindowPort`]
//! 隔离，Web 服务层只负责协议、连接与资源加载，不承载业务规则。

pub mod continuous_clock;
pub mod injection;
pub mod metrics;
pub mod ports;
pub mod state;
pub mod timer;
pub mod window_request;
pub mod workspace;

pub use ports::{NoopWindowPort, WindowPort};
pub use state::CoreRuntime;
pub use window_request::WindowRequest;
pub use workspace::WorkspaceRuntime;
