//! 主题与 UI 的公开视图：只描述前端需要展示的字段，不暴露磁盘路径。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use super::plugin::PluginReadme;

/// 内置默认 UI 标识：目录 `assets/ui/built-in.origin`。
pub const DEFAULT_UI_ID: &str = "built-in.origin";

/// 主题色阶预览：从主题 `common.css` 提取的关键颜色，供方形主题卡片展示。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThemePreviewView {
    /// 页面背景色。
    pub background: String,
    /// 主文字颜色。
    pub foreground: String,
    /// 卡片背景色。
    pub card: String,
    /// 主色。
    pub primary: String,
    /// 主色上的前景色。
    pub primary_foreground: String,
    /// 次色。
    pub secondary: String,
    /// 强调色。
    pub accent: String,
    /// 弱化背景色。
    pub muted: String,
    /// 侧边栏背景色。
    pub sidebar: String,
    /// 边框颜色。
    pub border: String,
    /// 图表色阶（5 个）。
    pub chart: Vec<String>,
}

/// 宿主前端看到的主题资源：只保留主题元数据与预览色阶，派生判断由前端组合。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThemeView {
    /// 主题标识 `<source>.<theme-name>`。
    pub theme_id: String,
    /// 主题来源标识。
    pub source: String,
    /// 展示名称。
    pub title: String,
    /// 主题版本。
    pub version: String,
    /// 作者。
    pub author: String,
    /// 一句话简介。
    pub description: String,
    /// 搜索关键字。
    pub keywords: Vec<String>,
    /// 主题声明支持的 UI 标识列表；`*` 表示通用主题。
    pub ui: Vec<String>,
    /// 主题色阶预览。
    pub preview: ThemePreviewView,
}

/// 主题详情：主题资源加说明书原文。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThemeDetailView {
    /// 主题资源。
    pub theme: ThemeView,
    /// 说明书原文；未声明或读取失败为空。
    pub readme: Option<PluginReadme>,
}

/// 宿主前端看到的 UI 资源：只保留 UI 元数据。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UiView {
    /// UI 标识 `<source>.<ui-name>`。
    pub ui_id: String,
    /// UI 来源标识。
    pub source: String,
    /// 展示名称。
    pub title: String,
    /// UI 版本。
    pub version: String,
    /// 作者。
    pub author: String,
    /// 一句话简介。
    pub description: String,
    /// 搜索关键字。
    pub keywords: Vec<String>,
}

/// UI 详情：UI 资源加说明书原文。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UiDetailView {
    /// UI 资源。
    pub ui: UiView,
    /// 说明书原文；缺失为空。
    pub readme: Option<PluginReadme>,
}

/// 主题定时切换单条规则：`start` / `end` 为本地时间 `HH:MM`，区间含 start 不含 end。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct ThemeScheduleRule {
    /// 开始时间 `HH:MM`。
    pub start: String,
    /// 结束时间 `HH:MM`；支持跨午夜，起止相同视为不生效。
    pub end: String,
    /// 目标主题标识；空字符串表示清空主题。
    pub theme: String,
}

/// 主题定时切换配置。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct ThemeScheduleConfig {
    /// 是否启用定时切换。
    pub enabled: bool,
    /// 按顺序匹配的规则列表，命中第一条生效。
    pub rules: Vec<ThemeScheduleRule>,
}
