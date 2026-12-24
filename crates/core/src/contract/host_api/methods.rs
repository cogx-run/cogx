//! Host API 方法名总表：宿主 UI 窗口共用同一套 ui-api，插件令牌一律不可调用。

/// 宿主方法名总表：新增或调整方法只改这里与分发处理器。
pub const HOST_METHODS: &[&str] = &[
    // workspace：工作区登记、详情、打开与外部目录
    "workspace.list",
    "workspace.detail",
    "workspace.create",
    "workspace.set",
    "workspace.delete",
    "workspace.open",
    "workspace.close",
    "workspace.move",
    "workspace.relocate",
    "workspace.reorder",
    "workspace.open_dir",
    "workspace.open_editor",
    // data：工作区数据管理
    "data.report",
    "data.residuals",
    "data.cleanup",
    "data.clear_site_data",
    // plugin：插件列表、详情、配置与源码操作
    "plugin.list",
    "plugin.detail",
    "plugin.set",
    "plugin.config.get",
    "plugin.config.set",
    "plugin.open",
    "plugin.close",
    "plugin.delete",
    "plugin.clone",
    "plugin.open_source_dir",
    // plugin.import：源码导入
    "plugin.import.prepare",
    "plugin.import.commit",
    "plugin.import.clipboard",
    // plugin.runtime：运行实例与窗口控制
    "plugin.runtime.list",
    "plugin.runtime.window.set",
    "plugin.runtime.window.switch_mode",
    "plugin.runtime.window.center",
    "plugin.runtime.window.devtools",
    // backup / preset / dock
    "backup.list",
    "backup.restore",
    "backup.cleanup",
    "preset.list",
    "preset.detail",
    "preset.set",
    "preset.delete",
    "preset.open",
    "preset.reopen_slot",
    "dock.get",
    "dock.set",
    // permission / trash
    "permission.list",
    "permission.detail",
    "permission.list_dirs",
    "permission.set",
    "trash.list",
    "trash.soft_delete",
    "trash.restore",
    "trash.purge",
    "trash.empty",
    // log / cache / settings / system / source
    "log.list",
    "log.export",
    "log.cleanup",
    "cache.list",
    "cache.clean",
    "settings.get",
    "settings.set",
    "system.autostart.get",
    "system.autostart.set",
    "source.mount.list",
    "source.mount.register",
    "source.mount.rescan",
    "source.mount.remove",
    // theme / ui：主题与 UI 管理
    "theme.list",
    "theme.detail",
    "theme.set",
    "theme.schedule.get",
    "theme.schedule.set",
    "theme.clone",
    "theme.delete",
    "ui.list",
    "ui.detail",
    "ui.set",
    // ui：语言、原生文案与开发者工具
    "ui.language.get",
    "ui.language.set",
    "ui.labels.set",
    "ui.devtools.open",
    // dialog：系统对话框与弹窗回调
    "dialog.pick_directory",
    "dialog.native_alert",
    "dialog.notify_ack",
    "dialog.confirm_respond",
    "dialog.fault_resolve",
    "dialog.auth_dismiss",
    "dialog.permission_open_center",
];

/// 判断方法名是否属于宿主 ui-api。
pub fn is_host_method(name: &str) -> bool {
    HOST_METHODS.contains(&name)
}
