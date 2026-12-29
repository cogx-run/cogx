// 程序坞契约：Dock 停靠边缘、排序项与 `dock.json` 配置。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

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

/// 程序坞排序项类型：插件或分屏预设。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum DockItemKind {
    Plugin,
    Preset,
}

/// 程序坞中的一个排序项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DockItem {
    /// 条目类型：插件或分屏预设。
    pub kind: DockItemKind,
    /// 插件标识或预设短 ID。
    pub id: String,
}

/// 工作区 `.cogx/dock.json` 配置：形态、独立排序、隐藏集合与独立窗口外观。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct DockConfig {
    /// 是否拆成独立 `dock.html` 窗口。
    pub detached: bool,
    /// 停靠边缘，当前仅左侧形态。
    pub edge: DockEdge,
    /// 插件与预设图标的独立排序。
    pub items: Vec<DockItem>,
    /// 被用户隐藏的图标集合；隐藏项不出现在程序坞上。
    pub hidden: Vec<DockItem>,
    /// 独立 Dock 窗口是否启用透明背景与毛玻璃；默认开启。
    pub transparent: bool,
    /// 独立 Dock 窗口是否显示系统标题栏与边框；默认关闭，由页面自绘标题栏。
    pub titlebar: bool,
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
        }
    }
}
