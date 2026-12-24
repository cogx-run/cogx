//! 主题与 UI 的公开视图与请求参数：只描述前端需要展示的字段，不暴露磁盘路径。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use super::identifiers::WorkspaceId;
use super::plugin::PluginReadme;

/// 内置默认 UI 标识：目录 `assets/ui/built-in.origin`。
pub const DEFAULT_UI_ID: &str = "built-in.origin";

/// 宿主前端看到的主题资源：只保留主题元数据，派生判断由前端组合。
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

/// `theme.set` 请求：不带 workspace_id 表示设置控制中心主题。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct ThemeSetParams {
    /// 目标工作区；控制中心主题为空。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 目标主题标识；空字符串表示清空主题。
    pub theme: String,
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

/// `theme.schedule.get` / `theme.schedule.set` 请求：不带 workspace_id 表示控制中心。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct ThemeScheduleSetParams {
    /// 目标工作区；控制中心时间表为空。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 目标时间表配置；读取时忽略。
    #[serde(default)]
    pub schedule: ThemeScheduleConfig,
}

/// `theme.schedule.get` 请求：只区分控制中心与工作区。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct ThemeScheduleGetParams {
    /// 目标工作区；控制中心为空。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
}

/// `theme.detail` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct ThemeDetailParams {
    /// 目标工作区；控制中心为空。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 目标主题标识。
    pub theme_id: String,
}

/// `theme.clone` 请求：把主题克隆到工作区私有目录。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct ThemeCloneParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 源主题标识。
    pub theme_id: String,
}

/// `theme.delete` 请求：不带 workspace_id 删除全局主题。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct ThemeDeleteParams {
    /// 目标工作区；全局主题为空。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 目标主题标识。
    pub theme_id: String,
}

/// `ui.set` 请求：切换全局 UI。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct UiSetParams {
    /// 目标 UI 标识。
    pub ui_id: String,
}

/// `ui.detail` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct UiDetailParams {
    /// 目标 UI 标识。
    pub ui_id: String,
}

/// `ui.language.set` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct UiLanguageSetParams {
    /// 目标界面语言。
    pub language: crate::contract::UiLanguage,
}

/// `ui.devtools.open` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct UiDevtoolsOpenParams {
    /// 目标窗口标签；为空或缺失返回参数错误。
    #[serde(default)]
    pub window_label: Option<String>,
}
