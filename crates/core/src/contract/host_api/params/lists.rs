//! 列表类宿主 API 请求参数：统一携带搜索、排序与分页字段。
//!
//! 各列表接口的筛选、排序与分页均由 Rust 端完成，前端只传查询参数并按页追加展示。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::identifiers::WorkspaceId;
use crate::contract::paging::SortOrder;

/// `workspace.list` 请求：搜索、排序与分页。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[serde(default)]
#[ts(export, optional_fields)]
pub struct WorkspaceListParams {
    /// 搜索关键字：匹配名称、短 ID 与路径。
    pub search: Option<String>,
    /// 排序字段：`default`（登记顺序）/ `name` / `id` / `last_opened`。
    pub sort: Option<String>,
    /// 排序方向，缺省为升序。
    pub order: Option<SortOrder>,
    /// 页码，从 1 开始。
    pub page: Option<u64>,
    /// 每页条数，缺省 30，最大 200。
    pub page_size: Option<u64>,
}

/// `plugin.list` 请求：工作区、筛选、排序与分页。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct PluginListParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 搜索关键字：匹配插件标识、名称、描述、作者与关键字。
    #[serde(default)]
    pub search: Option<String>,
    /// 来源过滤；缺省表示全部来源。
    #[serde(default)]
    pub source: Option<String>,
    /// 有效启用状态过滤；缺省表示全部。
    #[serde(default)]
    pub enabled: Option<bool>,
    /// 插件分类过滤：`private`（工作区私有）/ `added`（已添加到工作区）/ `missing`（已添加但无源码）/ `not_added`（未添加）。
    #[serde(default)]
    pub category: Option<String>,
    /// 排序字段：`default`（已添加到工作区在前、其余按名称）/ `name` / `id` / `source`。
    #[serde(default)]
    pub sort: Option<String>,
    /// 排序方向，缺省为升序。
    #[serde(default)]
    pub order: Option<SortOrder>,
    /// 页码，从 1 开始。
    #[serde(default)]
    pub page: Option<u64>,
    /// 每页条数，缺省 30，最大 200。
    #[serde(default)]
    pub page_size: Option<u64>,
}

/// `preset.list` 请求：工作区、搜索、排序与分页。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct PresetListParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 搜索关键字：匹配名称与预设短 ID。
    #[serde(default)]
    pub search: Option<String>,
    /// 排序字段：`default`（持久化清单顺序）/ `name` / `id`。
    #[serde(default)]
    pub sort: Option<String>,
    /// 排序方向，缺省为升序。
    #[serde(default)]
    pub order: Option<SortOrder>,
    /// 页码，从 1 开始。
    #[serde(default)]
    pub page: Option<u64>,
    /// 每页条数，缺省 30，最大 200。
    #[serde(default)]
    pub page_size: Option<u64>,
}

/// `plugin.instances.list` 请求：工作区、搜索、排序与分页。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct PluginInstanceListParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 搜索关键字：匹配插件标识、名称与运行形态。
    #[serde(default)]
    pub search: Option<String>,
    /// 排序字段：`default` / `title` / `id` / `started`。
    #[serde(default)]
    pub sort: Option<String>,
    /// 排序方向，缺省为升序。
    #[serde(default)]
    pub order: Option<SortOrder>,
    /// 页码，从 1 开始。
    #[serde(default)]
    pub page: Option<u64>,
    /// 每页条数，缺省 30，最大 200。
    #[serde(default)]
    pub page_size: Option<u64>,
}

/// `permission.list` 请求：工作区、搜索、排序与分页。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct PermissionListParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 搜索关键字：匹配插件标识。
    #[serde(default)]
    pub search: Option<String>,
    /// 排序字段：`default`（插件标识升序）/ `id`。
    #[serde(default)]
    pub sort: Option<String>,
    /// 排序方向，缺省为升序。
    #[serde(default)]
    pub order: Option<SortOrder>,
    /// 页码，从 1 开始。
    #[serde(default)]
    pub page: Option<u64>,
    /// 每页条数，缺省 30，最大 200。
    #[serde(default)]
    pub page_size: Option<u64>,
}

/// `ui.list` 请求：搜索、排序与分页。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[serde(default)]
#[ts(export, optional_fields)]
pub struct UiListParams {
    /// 搜索关键字：匹配 UI 标识、名称与描述。
    pub search: Option<String>,
    /// 排序字段：`default`（UI 标识升序）/ `title`。
    pub sort: Option<String>,
    /// 排序方向，缺省为升序。
    pub order: Option<SortOrder>,
    /// 页码，从 1 开始。
    pub page: Option<u64>,
    /// 每页条数，缺省 30，最大 200。
    pub page_size: Option<u64>,
}

/// `data.residuals` 请求：工作区、搜索、排序与分页。
#[derive(Debug, Clone, Deserialize, Serialize, TS)]
#[ts(export, optional_fields)]
pub struct DataResidualsParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 搜索关键字：匹配插件标识与插件名。
    #[serde(default)]
    pub search: Option<String>,
    /// 排序字段：`default`（插件标识升序）/ `size`。
    #[serde(default)]
    pub sort: Option<String>,
    /// 排序方向，缺省为升序。
    #[serde(default)]
    pub order: Option<SortOrder>,
    /// 页码，从 1 开始。
    #[serde(default)]
    pub page: Option<u64>,
    /// 每页条数，缺省 30，最大 200。
    #[serde(default)]
    pub page_size: Option<u64>,
}

/// `source.list` 请求：搜索、排序与分页。
#[derive(Debug, Clone, Default, Deserialize, Serialize, TS)]
#[serde(default)]
#[ts(export, optional_fields)]
pub struct SourceListParams {
    /// 搜索关键字：匹配挂载源标识、路径与插件名。
    pub search: Option<String>,
    /// 排序字段：`default`（来源标识升序）/ `id` / `updated` / `name`。
    pub sort: Option<String>,
    /// 排序方向，缺省为升序。
    pub order: Option<SortOrder>,
    /// 页码，从 1 开始。
    pub page: Option<u64>,
    /// 每页条数，缺省 30，最大 200。
    pub page_size: Option<u64>,
}
