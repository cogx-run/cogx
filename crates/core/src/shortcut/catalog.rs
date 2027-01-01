//! 可绑定事件静态目录：宿主与工作区主窗的固定事件清单、事件视图与默认绑定。

use std::collections::HashSet;

use crate::contract::SHORTCUT_ACTION_CONTROL_OPEN;
use crate::contract::SHORTCUT_ACTION_WORKSHOP_OPEN;
use crate::contract::SHORTCUT_PLUGIN_EVENT_PREFIX;
use crate::contract::ShortcutBinding;
use crate::contract::ShortcutEventView;
use crate::contract::ShortcutScope;

/// 单个可绑定事件声明。
pub struct ShortcutEventSpec {
    /// 事件标识。
    pub id: &'static str,
    /// 所属作用域。
    pub scope: ShortcutScope,
    /// 事件分组：host / workspace。
    pub group: &'static str,
    /// 展示标题（中文兜底文案，前端按 id 查多语言字典）。
    pub title: &'static str,
    /// 一句话描述。
    pub description: &'static str,
    /// 推荐快捷键。
    pub recommended: Option<&'static str>,
}

/// 宿主与工作区主窗的静态可绑定事件目录；插件事件在运行时从插件元数据合并。
pub const SHORTCUT_EVENT_SPECS: &[ShortcutEventSpec] = &[
    ShortcutEventSpec {
        id: SHORTCUT_ACTION_CONTROL_OPEN,
        scope: ShortcutScope::Global,
        group: "host",
        title: "打开控制中心",
        description: "显示并聚焦 CogX 控制中心",
        recommended: Some("Ctrl+Alt+Space"),
    },
    ShortcutEventSpec {
        id: SHORTCUT_ACTION_WORKSHOP_OPEN,
        scope: ShortcutScope::Global,
        group: "host",
        title: "打开 CogX 工坊",
        description: "打开控制中心并定位到 CogX 工坊首页",
        recommended: Some("Ctrl+Alt+W"),
    },
    ShortcutEventSpec {
        id: "workspace.tab.next",
        scope: ShortcutScope::InApp,
        group: "workspace",
        title: "下一个标签",
        description: "切换到右侧相邻标签页",
        recommended: Some("Ctrl+Tab"),
    },
    ShortcutEventSpec {
        id: "workspace.tab.previous",
        scope: ShortcutScope::InApp,
        group: "workspace",
        title: "上一个标签",
        description: "切换到左侧相邻标签页",
        recommended: Some("Ctrl+Shift+Tab"),
    },
    ShortcutEventSpec {
        id: "workspace.tab.close",
        scope: ShortcutScope::InApp,
        group: "workspace",
        title: "关闭当前标签",
        description: "关闭当前激活的工作区标签页",
        recommended: Some("Mod+W"),
    },
    ShortcutEventSpec {
        id: "workspace.sidebar.toggle",
        scope: ShortcutScope::InApp,
        group: "workspace",
        title: "展开 / 收起侧栏",
        description: "切换工作区主窗左侧栏的展开状态",
        recommended: Some("Mod+B"),
    },
    ShortcutEventSpec {
        id: "workspace.files.focus",
        scope: ShortcutScope::InApp,
        group: "workspace",
        title: "聚焦文件列表",
        description: "把键盘焦点移到工作区文件列表",
        recommended: Some("Mod+Shift+E"),
    },
    ShortcutEventSpec {
        id: "workspace.search.open",
        scope: ShortcutScope::InApp,
        group: "workspace",
        title: "打开工作区搜索",
        description: "弹出工作区文件与插件搜索窗",
        recommended: Some("Mod+K"),
    },
];

/// 按静态目录生成可绑定事件视图。
pub fn static_event_views() -> Vec<ShortcutEventView> {
    SHORTCUT_EVENT_SPECS
        .iter()
        .map(|spec| ShortcutEventView {
            id: spec.id.to_string(),
            scope: spec.scope,
            group: spec.group.to_string(),
            title: spec.title.to_string(),
            description: spec.description.to_string(),
            recommended: spec.recommended.map(str::to_string),
            plugin_id: None,
            plugin_name: None,
        })
        .collect()
}

/// 指定作用域的静态事件 id 集合。
pub fn static_event_ids(scope: ShortcutScope) -> HashSet<String> {
    SHORTCUT_EVENT_SPECS
        .iter()
        .filter(|spec| spec.scope == scope)
        .map(|spec| spec.id.to_string())
        .collect()
}

/// 工作区主窗预置的应用内快捷键行。
pub fn default_in_app_bindings() -> Vec<ShortcutBinding> {
    SHORTCUT_EVENT_SPECS
        .iter()
        .filter(|spec| spec.scope == ShortcutScope::InApp)
        .filter_map(|spec| {
            let recommended = spec.recommended?;
            Some(ShortcutBinding {
                accelerator: recommended.to_string(),
                events: vec![spec.id.to_string()],
                enabled: true,
            })
        })
        .collect()
}

/// 构造插件全局事件标识：`plugin:<插件标识>:<快捷键 id>`。
pub fn plugin_event_id(plugin_id: &str, shortcut_id: &str) -> String {
    format!("{SHORTCUT_PLUGIN_EVENT_PREFIX}{plugin_id}:{shortcut_id}")
}

/// 解析插件全局事件标识；仅在带 `plugin:` 前缀且含插件标识与快捷键 id 时返回两部分。
pub fn parse_plugin_event_id(event_id: &str) -> Option<(&str, &str)> {
    let rest = event_id.strip_prefix(SHORTCUT_PLUGIN_EVENT_PREFIX)?;
    let (plugin_id, shortcut_id) = rest.rsplit_once(':')?;
    if plugin_id.is_empty() || shortcut_id.is_empty() {
        return None;
    }
    Some((plugin_id, shortcut_id))
}
