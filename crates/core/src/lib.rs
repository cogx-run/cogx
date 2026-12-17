pub mod bus;
pub mod contract;
pub mod error;
pub mod identity;
pub mod plugin;

pub use bus::EventBus;
pub use contract::{
    ErrorCode, EventName, HostError, PluginError, PluginId, PluginMode, PluginName, SourceId,
    WorkspaceId,
};
pub use error::CogxError;
pub use identity::{
    plugin_domain, InstanceTable, MarkReadyOutcome, RunningInstance, Token, TokenIdentity,
    TokenTable,
};

/// 微内核门面结构体，所有核心模块围绕它挂载。
///
/// 设计约束：此类型及其所有子模块 **严禁** 依赖 Tauri / Webview / 任何平台 UI 库。
/// 纯净微内核只做协议契约、核心算法、调度状态机与无平台绑定的安全文件 IO。
pub struct CoreContext;
