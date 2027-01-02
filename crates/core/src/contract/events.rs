//! 事件名常量：宿主推送事件、插件保留事件与内部保留事件名的单一来源。
//!
//! TS 侧通过 `export_bindings_events` 生成到 `frontend/shared/types/events.ts`，禁止手写副本。

use crate::contract::identifiers::EventName;

/// 界面语言变化事件名。
pub const HOST_EVENT_LANGUAGE_CHANGED: &str = "language.changed";
/// 工作区登记或运行状态变化事件名。
pub const HOST_EVENT_WORKSPACES_CHANGED: &str = "workspace.changed";
/// 工作区插件清单或运行状态变化事件名。
pub const HOST_EVENT_PLUGINS_CHANGED: &str = "plugin.changed";
/// 分屏预设变化事件名。
pub const HOST_EVENT_PRESETS_CHANGED: &str = "preset.changed";
/// 程序坞配置变化事件名。
pub const HOST_EVENT_DOCK_CHANGED: &str = "dock.changed";
/// 聚焦分屏预设事件名。
pub const HOST_EVENT_PRESET_FOCUS: &str = "view.focus_preset";
/// 控制中心定位设置面板事件名。
pub const HOST_EVENT_SETTINGS_OPEN: &str = "view.settings_requested";
/// 插件授权变化事件名。
pub const HOST_EVENT_PERMISSIONS_CHANGED: &str = "permission.changed";
/// 导入进度事件名。
pub const HOST_EVENT_IMPORT_PROGRESS: &str = "import.progress";
/// 插件限流提示事件名。
pub const HOST_EVENT_PLUGIN_RATE_LIMIT: &str = "plugin.rate_limited";
/// 主题变化事件名。
pub const HOST_EVENT_THEME_CHANGED: &str = "theme.changed";
/// 宿主窗口主题样式链接推送事件名；负载 `{ links }`。
pub const HOST_EVENT_THEME_LINKS: &str = "theme.links_changed";
/// 开发者模式变化事件名；负载 `{ enabled }`。
pub const HOST_EVENT_DEVELOPER_MODE_CHANGED: &str = "developer_mode.changed";
/// 工作区标签页变化事件名；负载 `{ workspace_id, tabs, active_tab_id }`。
pub const HOST_EVENT_WORKSPACE_TABS: &str = "tab.changed";
/// 快捷键绑定或冲突状态变化事件名；负载为完整 `ShortcutListResult`。
pub const HOST_EVENT_SHORTCUT_CHANGED: &str = "shortcut.changed";

/// 宿主 ui-api 可接收的全部推送事件名。
pub const HOST_PUSH_EVENTS: [&str; 15] = [
    HOST_EVENT_WORKSPACES_CHANGED,
    HOST_EVENT_PLUGINS_CHANGED,
    HOST_EVENT_PRESETS_CHANGED,
    HOST_EVENT_DOCK_CHANGED,
    HOST_EVENT_PRESET_FOCUS,
    HOST_EVENT_SETTINGS_OPEN,
    HOST_EVENT_PERMISSIONS_CHANGED,
    HOST_EVENT_IMPORT_PROGRESS,
    HOST_EVENT_LANGUAGE_CHANGED,
    HOST_EVENT_PLUGIN_RATE_LIMIT,
    HOST_EVENT_THEME_CHANGED,
    HOST_EVENT_THEME_LINKS,
    HOST_EVENT_DEVELOPER_MODE_CHANGED,
    HOST_EVENT_WORKSPACE_TABS,
    HOST_EVENT_SHORTCUT_CHANGED,
];

/// 插件内部保留事件名：注入脚本消费，不投递给插件订阅。
pub const PLUGIN_INTERNAL_EVENT_PREFIX: &str = "_cogx_";
pub const PLUGIN_INTERNAL_RELOAD_EVENT: &str = "_cogx_reload";
pub const PLUGIN_INTERNAL_INJECT_EVENT: &str = "_cogx_inject";
pub const PLUGIN_INTERNAL_NAVBAR_EVENT: &str = "_cogx_navbar";
pub const PLUGIN_INTERNAL_THEME_EVENT: &str = "_cogx_theme";
pub const PLUGIN_INTERNAL_TIMER_EVENT: &str = "_cogx_timer";
pub const PLUGIN_INTERNAL_CONFIG_EVENT: &str = "_cogx_config";
pub const PLUGIN_INTERNAL_DEVELOPER_EVENT: &str = "_cogx_developer";
pub const PLUGIN_INTERNAL_SHORTCUT_EVENT: &str = "_cogx_shortcut";

/// 宿主保留事件名：页面可见性翻转；插件只能订阅，不能发送。
pub const PLUGIN_EVENT_VISIBILITY_CHANGE: &str = "visibility-change";
/// 宿主保留事件名：插件配置发生变化；插件只能订阅，不能发送。
pub const PLUGIN_EVENT_CONFIG_CHANGE: &str = "config-change";
/// 宿主保留事件名：实例语言或授权发生变化；插件只能订阅，不能发送。
pub const PLUGIN_EVENT_INSTANCE_CHANGE: &str = "instance-change";
/// 宿主保留事件名：用户点击插件通知卡；插件只能订阅，不能发送。
pub const PLUGIN_EVENT_NOTIFY_CLICK: &str = "notify-click";

/// 快捷键事件标识前缀：插件全局快捷键事件为 `plugin:<插件标识>:<快捷键 id>`。
pub const SHORTCUT_PLUGIN_EVENT_PREFIX: &str = "plugin:";
/// 快捷键宿主动作：打开控制中心；静态目录与宿主执行端共用同一常量。
pub const SHORTCUT_ACTION_CONTROL_OPEN: &str = "host.control.open";
/// 快捷键宿主动作：打开 CogX 工坊。
pub const SHORTCUT_ACTION_WORKSHOP_OPEN: &str = "host.workshop.open";

/// 插件不能通过 `events.emit` 发送的保留事件名。
pub const PLUGIN_RESERVED_EVENTS: [&str; 4] = EventName::RESERVED;

// ============================================================================
// 单元测试
// ============================================================================

#[cfg(test)]
mod tests {
    use super::HOST_PUSH_EVENTS;
    use super::PLUGIN_EVENT_CONFIG_CHANGE;
    use super::PLUGIN_EVENT_INSTANCE_CHANGE;
    use super::PLUGIN_EVENT_NOTIFY_CLICK;
    use super::PLUGIN_EVENT_VISIBILITY_CHANGE;
    use super::PLUGIN_INTERNAL_CONFIG_EVENT;
    use super::PLUGIN_INTERNAL_DEVELOPER_EVENT;
    use super::PLUGIN_INTERNAL_EVENT_PREFIX;
    use super::PLUGIN_INTERNAL_INJECT_EVENT;
    use super::PLUGIN_INTERNAL_NAVBAR_EVENT;
    use super::PLUGIN_INTERNAL_RELOAD_EVENT;
    use super::PLUGIN_INTERNAL_SHORTCUT_EVENT;
    use super::PLUGIN_INTERNAL_THEME_EVENT;
    use super::PLUGIN_INTERNAL_TIMER_EVENT;
    use super::PLUGIN_RESERVED_EVENTS;
    use super::SHORTCUT_ACTION_CONTROL_OPEN;
    use super::SHORTCUT_ACTION_WORKSHOP_OPEN;
    use super::SHORTCUT_PLUGIN_EVENT_PREFIX;

    // 覆盖：导出事件名常量到共享类型目录，供 ui-api 与 plugin-api 直接引用。
    #[test]
    fn export_bindings_events() -> anyhow::Result<()> {
        let directory = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("frontend")
            .join("shared")
            .join("types");
        std::fs::create_dir_all(&directory)?;
        let mut output = String::new();
        output.push_str("// 由 Rust 契约事件常量自动生成，禁止手改。\n\n");
        output.push_str("export const HOST_PUSH_EVENTS = [\n");
        for event in HOST_PUSH_EVENTS {
            output.push_str(&format!("  \"{event}\",\n"));
        }
        output.push_str("] as const;\n\n");
        output.push_str(&format!(
            "export const PLUGIN_INTERNAL_EVENT_PREFIX = \"{PLUGIN_INTERNAL_EVENT_PREFIX}\";\n"
        ));
        output.push_str(&format!(
            "export const PLUGIN_INTERNAL_RELOAD_EVENT = \"{PLUGIN_INTERNAL_RELOAD_EVENT}\";\n"
        ));
        output.push_str(&format!(
            "export const PLUGIN_INTERNAL_INJECT_EVENT = \"{PLUGIN_INTERNAL_INJECT_EVENT}\";\n"
        ));
        output.push_str(&format!(
            "export const PLUGIN_INTERNAL_NAVBAR_EVENT = \"{PLUGIN_INTERNAL_NAVBAR_EVENT}\";\n"
        ));
        output.push_str(&format!(
            "export const PLUGIN_INTERNAL_THEME_EVENT = \"{PLUGIN_INTERNAL_THEME_EVENT}\";\n"
        ));
        output.push_str(&format!(
            "export const PLUGIN_INTERNAL_TIMER_EVENT = \"{PLUGIN_INTERNAL_TIMER_EVENT}\";\n"
        ));
        output.push_str(&format!(
            "export const PLUGIN_INTERNAL_CONFIG_EVENT = \"{PLUGIN_INTERNAL_CONFIG_EVENT}\";\n"
        ));
        output.push_str(&format!(
            "export const PLUGIN_INTERNAL_DEVELOPER_EVENT = \"{PLUGIN_INTERNAL_DEVELOPER_EVENT}\";\n"
        ));
        output.push_str(&format!(
            "export const PLUGIN_INTERNAL_SHORTCUT_EVENT = \"{PLUGIN_INTERNAL_SHORTCUT_EVENT}\";\n"
        ));
        output.push_str(&format!(
            "export const SHORTCUT_PLUGIN_EVENT_PREFIX = \"{SHORTCUT_PLUGIN_EVENT_PREFIX}\";\n"
        ));
        output.push_str(&format!(
            "export const SHORTCUT_ACTION_CONTROL_OPEN = \"{SHORTCUT_ACTION_CONTROL_OPEN}\";\n"
        ));
        output.push_str(&format!(
            "export const SHORTCUT_ACTION_WORKSHOP_OPEN = \"{SHORTCUT_ACTION_WORKSHOP_OPEN}\";\n"
        ));
        output.push_str("export const PLUGIN_RESERVED_EVENTS = [\n");
        for event in PLUGIN_RESERVED_EVENTS {
            output.push_str(&format!("  \"{event}\",\n"));
        }
        output.push_str("] as const;\n\n");
        output.push_str(&format!(
            "export const PLUGIN_EVENT_VISIBILITY_CHANGE = \"{PLUGIN_EVENT_VISIBILITY_CHANGE}\";\n"
        ));
        output.push_str(&format!(
            "export const PLUGIN_EVENT_CONFIG_CHANGE = \"{PLUGIN_EVENT_CONFIG_CHANGE}\";\n"
        ));
        output.push_str(&format!(
            "export const PLUGIN_EVENT_INSTANCE_CHANGE = \"{PLUGIN_EVENT_INSTANCE_CHANGE}\";\n"
        ));
        output.push_str(&format!(
            "export const PLUGIN_EVENT_NOTIFY_CLICK = \"{PLUGIN_EVENT_NOTIFY_CLICK}\";\n"
        ));
        std::fs::write(directory.join("events.ts"), output)?;
        Ok(())
    }
}
