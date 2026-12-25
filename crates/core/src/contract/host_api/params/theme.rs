// 主题与 UI 管理的宿主 API 请求参数：字段与 wire 方法一一对应。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::identifiers::WorkspaceId;

/// `theme.list` 请求：控制中心不带 workspace_id，工作区菜单携带当前工作区。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[serde(default)]
#[ts(export, optional_fields)]
pub struct ThemeListParams {
    /// 目标工作区；控制中心视角为空。
    pub workspace_id: Option<WorkspaceId>,
}

/// `theme.set` 请求：不带 workspace_id 表示设置控制中心主题。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct ThemeSetParams {
    /// 目标工作区；控制中心主题为空。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 目标主题标识；空字符串表示清空主题。
    pub theme: String,
}

/// `theme.schedule.get` 请求：只区分控制中心与工作区。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[serde(default)]
#[ts(export, optional_fields)]
pub struct ThemeScheduleGetParams {
    /// 目标工作区；控制中心为空。
    pub workspace_id: Option<WorkspaceId>,
}

/// `theme.schedule.set` 请求：不带 workspace_id 表示控制中心。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[serde(default)]
#[ts(export, optional_fields)]
pub struct ThemeScheduleSetParams {
    /// 目标工作区；控制中心时间表为空。
    pub workspace_id: Option<WorkspaceId>,
    /// 目标时间表配置。
    pub schedule: crate::contract::ThemeScheduleConfig,
}

/// `theme.detail` 请求。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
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
#[ts(export, optional_fields)]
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

/// `ui.devtools.open` 请求：打开指定窗口标签的开发者工具。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct UiDevtoolsOpenParams {
    /// 目标窗口标签；必填且不能为空。
    pub window_label: String,
}
