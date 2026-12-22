//! Host API 契约：方法描述表、作用域规则与请求参数类型。
//!
//! 方法名、允许的窗口作用域与参数要求集中在这里，`HostScope` 与分发层都从这张表读取，
//! 不再各自维护一份方法清单。请求参数类型由 ts-rs 生成到前端共享类型目录。

pub mod methods;
pub mod params;

pub use methods::{
    HOST_METHODS, HostMethodSpec, HostScopeKind, SubjectRule, WorkspaceRule, host_method_spec,
};
pub use params::{
    NotifyAckAction, NotifyAckParams, PermissionNetworkPatch, PermissionUpdateParams,
    PermissionWorkspacePatch, PluginConfigSetParams, PluginUpdateParams, PluginUpdatePatch,
    PluginWindowUpdateParams, SourceMountIdParams, SourceMountRegisterParams,
    SystemAutostartSetParams, SystemProxySetParams, WorkspaceCleanupParams, WorkspaceCleanupTarget,
    WorkspaceUpdateParams,
};

#[cfg(test)]
mod tests;
