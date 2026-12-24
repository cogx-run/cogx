//! 主题与 UI 的公开视图与请求参数：只描述前端需要展示的字段，不暴露磁盘路径。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use super::identifiers::WorkspaceId;

/// 内置默认 UI 标识：目录 `assets/ui/built-in.origin`。
pub const DEFAULT_UI_ID: &str = "built-in.origin";

/// 宿主前端看到的主题条目：来源、展示信息与兼容的 UI 列表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThemeView {
    /// 主题标识 `<source>.<theme-name>`。
    pub theme_id: String,
    /// 主题名（标识中点后的部分）。
    pub theme_name: String,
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
    /// 是否随客户端打包的内置主题。
    pub built_in: bool,
    /// 是否允许删除（内置主题不可删除）。
    pub removable: bool,
}

/// 宿主前端看到的 UI 条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UiView {
    /// UI 标识 `<source>.<ui-name>`。
    pub ui_id: String,
    /// UI 名（标识中点后的部分）。
    pub ui_name: String,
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
    /// 是否随客户端打包的内置 UI。
    pub built_in: bool,
    /// 当前是否启用。
    pub active: bool,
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

/// `theme.readme` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct ThemeReadmeParams {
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

/// `ui.readme` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct UiReadmeParams {
    /// 目标 UI 标识。
    pub ui_id: String,
}
