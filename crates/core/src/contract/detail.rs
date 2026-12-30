//! 独立详情窗口目标类型：插件详情、分屏预设编辑与说明书共用。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

/// 详情窗口类型：决定窗口标签、加载地址查询串与界面内容。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DetailKind {
    /// 插件详情。
    Plugin,
    /// 分屏预设编辑或详情。
    Preset,
    /// 主题说明书。
    Theme,
    /// UI 说明书。
    Ui,
}

impl DetailKind {
    /// 稳定文本标识：用于窗口标签、地址查询串与日志。
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Plugin => "plugin",
            Self::Preset => "preset",
            Self::Theme => "theme",
            Self::Ui => "ui",
        }
    }
}
