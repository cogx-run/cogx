//! 宿主推送事件描述表：事件名、接收范围与工作区归属规则。
//!
//! Core 只定义事件语义与接收范围；Web 服务层按 `HostScope` 过滤并编码发送。

/// 事件接收范围。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostEventAudience {
    /// 全部宿主窗口（含 dialog 浮窗）接收。
    Global,
    /// 控制中心与工作区窗口接收，dialog 浮窗不接收。
    Workspace,
    /// 仅控制中心接收。
    ControlOnly,
}

/// 一条宿主事件描述。
#[derive(Debug, Clone, Copy)]
pub struct HostEventSpec {
    /// 事件名。
    pub name: &'static str,
    /// 接收范围。
    pub audience: HostEventAudience,
    /// 工作区窗口是否必须匹配事件数据里的 `workspace_id`。
    pub workspace_scoped: bool,
}

// 宿主事件总表：新增事件只改这里与触发点。
macro_rules! host_event {
    ($name:literal, $audience:ident, $scoped:literal) => {
        HostEventSpec {
            name: $name,
            audience: HostEventAudience::$audience,
            workspace_scoped: $scoped,
        }
    };
}

/// 全部宿主推送事件。
pub const HOST_EVENTS: &[HostEventSpec] = &[
    host_event!("language-changed", Global, false),
    host_event!("import-progress", ControlOnly, false),
    host_event!("plugins-changed", Workspace, true),
    host_event!("workspaces-changed", Workspace, true),
    host_event!("permissions-changed", Workspace, true),
    host_event!("presets-changed", Workspace, true),
    host_event!("dock-changed", Workspace, true),
    host_event!("preset-focus", Workspace, true),
    host_event!("settings-open", ControlOnly, false),
    host_event!("plugin-rate-limit", ControlOnly, false),
    host_event!("theme-changed", Workspace, true),
];

/// 按事件名查描述表。
pub fn host_event_spec(name: &str) -> Option<&'static HostEventSpec> {
    HOST_EVENTS.iter().find(|spec| spec.name == name)
}
