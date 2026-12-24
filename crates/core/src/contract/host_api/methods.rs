//! Host 方法描述表：方法名、窗口作用域、workspace 参数与主体校验规则。

/// 宿主方法允许的窗口作用域类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostScopeKind {
    /// 仅控制中心可调用。
    ControlOnly,
    /// 工作区窗口可调用，控制中心始终可调用。
    Workspace,
    /// 任意宿主窗口可调用（含全部 dialog 浮窗）。
    AnyHost,
    /// 通知卡窗专用。
    DialogNotify,
    /// 确认浮窗专用。
    DialogConfirm,
    /// 故障弹窗专用。
    DialogFault,
    /// 授权提示窗专用。
    DialogAuth,
}

/// 方法对 `workspace_id` 入参的要求。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceRule {
    /// 不要求 workspace_id。
    None,
    /// 必须携带 workspace_id，且工作区窗口必须与自身工作区一致。
    Required,
    /// 可选携带 workspace_id；携带时工作区窗口必须与自身工作区一致。
    Optional,
}

/// 弹窗作用域需要校验的主体字段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubjectRule {
    /// 不校验主体字段。
    None,
    /// 校验 `notification_id`。
    NotificationId,
    /// 校验 `request_id`。
    ConfirmRequestId,
    /// 校验 `fault_id`。
    FaultId,
    /// 校验 `workspace_id` 与 `plugin_id` 均匹配授权提示窗。
    AuthTarget,
    /// `window_label` 非空时必须与当前窗口标签一致。
    SelfWindowLabel,
}

/// 一条宿主方法描述：名称、允许作用域、workspace 参数要求与主体校验规则。
#[derive(Debug, Clone, Copy)]
pub struct HostMethodSpec {
    /// 线上传输的方法名。
    pub name: &'static str,
    /// 允许的窗口作用域类别。
    pub scope: HostScopeKind,
    /// `workspace_id` 入参要求。
    pub workspace: WorkspaceRule,
    /// 主体字段校验规则。
    pub subject: SubjectRule,
}

// 宿主方法总表：新增或调整方法只改这里与分发处理器。
macro_rules! host_method {
    ($name:literal, $scope:ident, $workspace:ident, $subject:ident) => {
        HostMethodSpec {
            name: $name,
            scope: HostScopeKind::$scope,
            workspace: WorkspaceRule::$workspace,
            subject: SubjectRule::$subject,
        }
    };
}

pub const HOST_METHODS: &[HostMethodSpec] = &[
    // workspace：工作区登记、详情、打开与外部目录
    host_method!("workspace.list", Workspace, Optional, None),
    host_method!("workspace.detail", Workspace, Required, None),
    host_method!("workspace.create", ControlOnly, None, None),
    host_method!("workspace.set", ControlOnly, Required, None),
    host_method!("workspace.delete", ControlOnly, Required, None),
    host_method!("workspace.open", Workspace, Required, None),
    host_method!("workspace.close", ControlOnly, Required, None),
    host_method!("workspace.move", ControlOnly, Required, None),
    host_method!("workspace.relocate", ControlOnly, Required, None),
    host_method!("workspace.reorder", ControlOnly, None, None),
    host_method!("workspace.open_dir", ControlOnly, Required, None),
    host_method!("workspace.open_editor", ControlOnly, Required, None),
    // data：工作区数据管理
    host_method!("data.report", Workspace, Required, None),
    host_method!("data.residuals", Workspace, Required, None),
    host_method!("data.cleanup", Workspace, Required, None),
    host_method!("data.clear_site_data", ControlOnly, Required, None),
    // plugin：插件列表、详情、配置与源码操作
    host_method!("plugin.list", Workspace, Required, None),
    host_method!("plugin.detail", Workspace, Required, None),
    host_method!("plugin.set", Workspace, Required, None),
    host_method!("plugin.config.get", ControlOnly, Required, None),
    host_method!("plugin.config.set", ControlOnly, Required, None),
    host_method!("plugin.open", Workspace, Required, None),
    host_method!("plugin.close", Workspace, Required, None),
    host_method!("plugin.delete", ControlOnly, Required, None),
    host_method!("plugin.clone", Workspace, Required, None),
    host_method!("plugin.open_source_dir", ControlOnly, Required, None),
    // plugin.import：源码导入
    host_method!("plugin.import.prepare", Workspace, Optional, None),
    host_method!("plugin.import.commit", Workspace, Required, None),
    host_method!("plugin.import.clipboard", Workspace, Required, None),
    // plugin.runtime：运行实例与窗口控制
    host_method!("plugin.runtime.list", Workspace, Required, None),
    host_method!("plugin.runtime.window.set", Workspace, Required, None),
    host_method!(
        "plugin.runtime.window.switch_mode",
        Workspace,
        Required,
        None
    ),
    host_method!("plugin.runtime.window.center", Workspace, Required, None),
    host_method!("plugin.runtime.window.devtools", Workspace, Required, None),
    // backup / preset / dock
    host_method!("backup.list", Workspace, Required, None),
    host_method!("backup.restore", Workspace, Required, None),
    host_method!("backup.cleanup", Workspace, Required, None),
    host_method!("preset.list", Workspace, Required, None),
    host_method!("preset.detail", Workspace, Required, None),
    host_method!("preset.set", Workspace, Required, None),
    host_method!("preset.delete", Workspace, Required, None),
    host_method!("preset.open", Workspace, Required, None),
    host_method!("preset.reopen_slot", Workspace, Required, None),
    host_method!("dock.get", Workspace, Required, None),
    host_method!("dock.set", Workspace, Required, None),
    // permission / trash
    host_method!("permission.list", Workspace, Required, None),
    host_method!("permission.detail", Workspace, Required, None),
    host_method!("permission.list_dirs", Workspace, Required, None),
    host_method!("permission.set", Workspace, Required, None),
    host_method!("trash.list", Workspace, Required, None),
    host_method!("trash.soft_delete", Workspace, Required, None),
    host_method!("trash.restore", Workspace, Required, None),
    host_method!("trash.purge", Workspace, Required, None),
    host_method!("trash.empty", Workspace, Required, None),
    // log / cache / settings / system / source
    host_method!("log.list", ControlOnly, Optional, None),
    host_method!("log.export", ControlOnly, Optional, None),
    host_method!("log.cleanup", ControlOnly, Optional, None),
    host_method!("cache.list", ControlOnly, None, None),
    host_method!("cache.clean", ControlOnly, None, None),
    host_method!("settings.get", ControlOnly, None, None),
    host_method!("settings.set", ControlOnly, None, None),
    host_method!("system.autostart.get", ControlOnly, None, None),
    host_method!("system.autostart.set", ControlOnly, None, None),
    host_method!("source.mount.list", ControlOnly, None, None),
    host_method!("source.mount.register", ControlOnly, None, None),
    host_method!("source.mount.rescan", ControlOnly, None, None),
    host_method!("source.mount.remove", ControlOnly, None, None),
    // theme / ui：主题与 UI 管理
    host_method!("theme.list", Workspace, Optional, None),
    host_method!("theme.detail", Workspace, Optional, None),
    host_method!("theme.set", Workspace, Optional, None),
    host_method!("theme.schedule.get", Workspace, Optional, None),
    host_method!("theme.schedule.set", Workspace, Optional, None),
    host_method!("theme.clone", Workspace, Required, None),
    host_method!("theme.delete", Workspace, Optional, None),
    host_method!("ui.list", ControlOnly, None, None),
    host_method!("ui.detail", ControlOnly, None, None),
    host_method!("ui.set", ControlOnly, None, None),
    // ui：语言、原生文案与开发者工具
    host_method!("ui.language.get", AnyHost, None, None),
    host_method!("ui.language.set", ControlOnly, None, None),
    host_method!("ui.labels.set", AnyHost, None, None),
    host_method!("ui.devtools.open", AnyHost, None, SelfWindowLabel),
    // dialog：系统对话框与弹窗回调
    host_method!("dialog.pick_directory", Workspace, Optional, None),
    host_method!("dialog.native_alert", AnyHost, None, None),
    host_method!("dialog.notify_ack", DialogNotify, None, NotificationId),
    host_method!(
        "dialog.confirm_respond",
        DialogConfirm,
        None,
        ConfirmRequestId
    ),
    host_method!("dialog.fault_resolve", DialogFault, None, FaultId),
    host_method!("dialog.auth_dismiss", DialogAuth, None, None),
    host_method!(
        "dialog.permission_open_center",
        DialogAuth,
        None,
        AuthTarget
    ),
];

/// 按方法名查描述表；未登记的方法一律拒绝。
pub fn host_method_spec(name: &str) -> Option<&'static HostMethodSpec> {
    HOST_METHODS.iter().find(|spec| spec.name == name)
}
