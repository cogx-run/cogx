// 宿主 API 分页列表响应：统一携带当前页、每页条数、总数与是否还有下一页。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::control::ResidualEntryView;
use crate::contract::control::RunningPluginView;
use crate::contract::control::ThemeBackupResidualView;
use crate::contract::host::BackupView;
use crate::contract::host::PermissionRecordView;
use crate::contract::host::PluginView;
use crate::contract::host::WorkspaceView;
use crate::contract::preset::PresetView;
use crate::contract::source::MountSourceView;
use crate::contract::theme::ThemePreviewView;
use crate::contract::theme::ThemeView;
use crate::contract::theme::UiView;

use super::PluginCategoryCounts;

/// `workspace.list` / `workspace.reorder` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkspaceListResult {
    /// 工作区资源列表（当前页）。
    pub items: Vec<WorkspaceView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `data.residuals` 响应：当前页残留条目与报告摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DataResidualsResult {
    /// 当前页的残留条目列表。
    pub items: Vec<ResidualEntryView>,
    /// 主题已不存在的备份目录列表（不随分页变化）。
    pub theme_backups: Vec<ThemeBackupResidualView>,
    /// 本次扫描时间（Unix 毫秒）。
    pub collected_at: i64,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `plugin.list` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginListResult {
    /// 插件资源列表（当前页）。
    pub items: Vec<PluginView>,
    /// 当前工作区全部插件的来源清单，供前端来源筛选使用。
    pub sources: Vec<String>,
    /// 按分类统计的插件数量（搜索、来源与启用筛选之后，分类筛选之前）。
    pub category_counts: PluginCategoryCounts,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `plugin.instances.list` 响应。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginInstanceListResult {
    /// 运行中插件实例列表（当前页）。
    pub items: Vec<RunningPluginView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `backup.list` 响应：按页返回备份快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct BackupListResult {
    /// 当前页的备份快照列表。
    pub items: Vec<BackupView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配筛选条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `preset.list` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PresetListResult {
    /// 分屏预设列表（当前页）。
    pub items: Vec<PresetView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `permission.list` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PermissionListResult {
    /// 授权记录条目（当前页）。
    pub items: Vec<PermissionRecordView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `source.list` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MountSourceListResult {
    /// 挂载源列表（当前页）。
    pub items: Vec<MountSourceView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `theme.list` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ThemeListResult {
    /// 主题资源列表（当前页）。
    pub items: Vec<ThemeView>,
    /// 默认基调色阶预览。
    pub base_preview: ThemePreviewView,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}

/// `ui.list` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct UiListResult {
    /// UI 资源列表（当前页）。
    pub items: Vec<UiView>,
    /// 当前页码，从 1 开始。
    pub page: u64,
    /// 每页条数。
    pub page_size: u64,
    /// 匹配条件的总条数。
    pub total: u64,
    /// 是否还有下一页。
    pub has_more: bool,
}
