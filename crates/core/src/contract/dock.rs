// 程序坞契约：Dock 停靠边缘、排序项、分类标签与 `dock.json` 配置。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// 默认分类标签标识：插件、Weblet、分屏预设、程序启动器，固定存在且不可删除。
pub const DOCK_DEFAULT_CATEGORY_IDS: [&str; 4] = ["plugin", "weblet", "preset", "launcher"];

/// 默认分类标签顺序。
pub fn default_dock_category_order() -> Vec<String> {
    DOCK_DEFAULT_CATEGORY_IDS
        .iter()
        .map(|id| (*id).to_string())
        .collect()
}

/// Dock 栏停靠边缘；当前只使用左侧。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum DockEdge {
    /// 停靠左侧。
    #[default]
    Left,
    /// 停靠右侧。
    Right,
    /// 停靠顶部。
    Top,
    /// 停靠底部。
    Bottom,
}

/// 程序坞排序项类型：插件、分屏预设或程序启动器。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum DockItemKind {
    Plugin,
    Preset,
    Launcher,
}

/// 程序坞中的一个排序项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DockItem {
    /// 条目类型：插件、分屏预设或程序启动器。
    pub kind: DockItemKind,
    /// 插件标识、预设短 ID 或程序启动器标识。
    pub id: String,
}

/// 程序坞自定义分类：用户新增的分类标签，按创建顺序保存。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DockCategory {
    /// 分类标识：`custom.<哈希>`。
    pub category_id: String,
    /// 分类名称（用户输入）。
    pub name: String,
}

/// 条目自定义分类归属（单选独占）：每个条目最多归属一个自定义分类，命中时不再属于默认分类。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DockItemCategory {
    /// 条目。
    pub item: DockItem,
    /// 自定义分类标识。
    pub category_id: String,
}

/// 工作区 `.cogx/dock.json` 配置：形态、独立排序、隐藏集合、分类标签与独立窗口外观。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct DockConfig {
    /// 是否拆成独立 `dock.html` 窗口。
    pub detached: bool,
    /// 停靠边缘，当前仅左侧形态。
    pub edge: DockEdge,
    /// 插件、预设与程序启动器的独立排序。
    pub items: Vec<DockItem>,
    /// 被用户隐藏的条目集合（可见性开关，不是分类）；隐藏项不出现在插件坞上，只在插件坞设置的已隐藏弹窗中列出。
    pub hidden: Vec<DockItem>,
    /// 独立 Dock 窗口是否启用透明背景与毛玻璃；默认开启。
    pub transparent: bool,
    /// 独立 Dock 窗口是否显示系统标题栏与边框；默认关闭，由页面自绘标题栏。
    pub titlebar: bool,
    /// 用户新增的自定义分类标签。
    pub categories: Vec<DockCategory>,
    /// 分类标签顺序：默认分类标识与自定义分类标识混排。
    pub category_order: Vec<String>,
    /// 条目的自定义分类归属（单选独占）：命中时条目只属于该自定义分类，否则按类型归入默认分类。
    pub assignments: Vec<DockItemCategory>,
    /// 插件坞中已折叠的分类标签标识。
    pub collapsed: Vec<String>,
}

impl Default for DockConfig {
    fn default() -> Self {
        Self {
            detached: false,
            edge: DockEdge::Left,
            items: Vec::new(),
            hidden: Vec::new(),
            transparent: true,
            titlebar: false,
            categories: Vec::new(),
            category_order: default_dock_category_order(),
            assignments: Vec::new(),
            collapsed: Vec::new(),
        }
    }
}
