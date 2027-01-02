//! CogX 工坊发布流程的契约类型：发布视图、建源测试与发布产物结果。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::identifiers::PluginId;
use crate::contract::identifiers::PluginName;
use crate::contract::identifiers::SourceId;
use crate::contract::identifiers::WorkspaceId;

/// 工坊已添加源的种类；当前仅挂载源与 GitHub 源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum WorkshopSourceKind {
    /// 工作区私有插件（开发源，用于标识发布候选来源）。
    Local,
    /// 本地挂载源（开发源，暂不支持作为发布目标）。
    Mount,
    /// GitHub 清单源（可通过手动复制粘贴发布）。
    Github,
}

/// 可选的发布目标源选项：覆盖全部已添加的源。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopSourceOption {
    /// 来源标识。
    pub source_id: SourceId,
    /// 展示名称。
    pub title: String,
    /// 源种类。
    pub kind: WorkshopSourceKind,
    /// 是否可作为发布目标；挂载源等开发源为 false。
    pub eligible: bool,
    /// GitHub 仓库全名 `owner/repo`；非 GitHub 源为空。
    pub repo: Option<String>,
    /// 源清单条目数量；挂载源为空。
    pub entry_count: Option<u64>,
}

/// 发布候选插件的字段行号提示：定位 `index.html` 中 `#cogx-meta` 各字段所在行。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishLineHints {
    /// `title` 字段所在行（1 起）。
    pub title: Option<u32>,
    /// `version` 字段所在行。
    pub version: Option<u32>,
    /// `description` 字段所在行。
    pub description: Option<u32>,
    /// `author` 字段所在行。
    pub author: Option<u32>,
    /// `keywords` 字段所在行。
    pub keywords: Option<u32>,
    /// `icon` 字段所在行。
    pub icon: Option<u32>,
}

/// 发布校验问题：字段、问题代码与对应行号；文案由前端按代码本地化。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishProblem {
    /// 字段名：`title` / `version` 等。
    pub field: String,
    /// 问题代码：`missing_title` / `invalid_version` 等。
    pub code: String,
    /// 字段所在行号（1 起）；无法定位时为空。
    pub line: Option<u32>,
}

/// 发布候选插件：自动侦测的只读字段、行号提示与校验问题。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishCandidate {
    /// 插件所在工作区短 ID；仅工作区私有插件有值，挂载源插件为空。
    pub workspace_id: Option<WorkspaceId>,
    /// 插件标识（开发源命名空间）。
    pub plugin_id: PluginId,
    /// 插件名。
    pub plugin_name: PluginName,
    /// 所属开发源标识。
    pub source_id: SourceId,
    /// 所属开发源展示名。
    pub source_title: String,
    /// 开发源种类。
    pub source_kind: WorkshopSourceKind,
    /// 标题。
    pub title: String,
    /// 语义化版本。
    pub version: String,
    /// 一句话简介。
    pub description: String,
    /// 作者。
    pub author: String,
    /// 关键词。
    pub keywords: Vec<String>,
    /// 图标相对路径。
    pub icon: Option<String>,
    /// 权限用途摘要行。
    pub permission_lines: Vec<String>,
    /// 字段行号提示。
    pub lines: WorkshopPublishLineHints,
    /// 校验问题。
    pub problems: Vec<WorkshopPublishProblem>,
    /// 是否可发布（无阻塞问题）。
    pub publishable: bool,
}

/// `workshop.publish_view` 响应：全部已添加源与当前工作区可发布插件候选。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishViewResult {
    /// 全部已添加的源。
    pub sources: Vec<WorkshopSourceOption>,
    /// 当前工作区可发布插件候选。
    pub candidates: Vec<WorkshopPublishCandidate>,
}

/// `workshop.publish_view` 请求：不绑定工作区，返回所有工作区私有插件与挂载源插件候选。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishViewParams {}

/// `workshop.source_prepare` 请求：生成建源指引用的 cogx-source.json 内容。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkshopSourcePrepareParams {
    /// GitHub 仓库地址（`owner/repo` 或仓库链接）。
    pub repo: String,
    /// 源名称；为空时用仓库名。
    #[serde(default)]
    pub title: String,
    /// 源简介。
    #[serde(default)]
    pub description: String,
    /// 源作者。
    #[serde(default)]
    pub author: String,
}

/// `workshop.source_prepare` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopSourcePrepareResult {
    /// 计算出的来源标识 `github-<32hex>`。
    pub source_id: SourceId,
    /// 归一化后的仓库 `owner/repo`。
    pub repo: String,
    /// 仓库里是否已存在 cogx-source.json。
    pub has_existing: bool,
    /// 可复制到仓库根目录的 cogx-source.json 内容。
    pub source_json: String,
    /// 源名称。
    pub title: String,
    /// 源简介。
    pub description: String,
    /// 源作者。
    pub author: String,
    /// 现有清单条目数量；新建源为 0。
    pub entry_count: u64,
}

/// `workshop.source_test` 请求：测试 GitHub 仓库是否已建立可用源。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopSourceRepoParams {
    /// GitHub 仓库地址。
    pub repo: String,
}

/// `workshop.source_test` 响应：建源成功后的源摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopSourceTestResult {
    /// 来源标识。
    pub source_id: SourceId,
    /// 归一化仓库名。
    pub repo: String,
    /// 源名称。
    pub title: String,
    /// 源简介。
    pub description: String,
    /// 源作者。
    pub author: String,
    /// 清单条目数量。
    pub entry_count: u64,
    /// 清单更新时间。
    pub updated_at: Option<String>,
}

/// `workshop.publish_prepare` 请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishPrepareParams {
    /// 工作区短 ID；仅工作区私有插件需要，挂载源插件为空。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 要发布的插件标识。
    pub plugin_id: PluginId,
    /// 发布目标 GitHub 源标识。
    pub source_id: SourceId,
}

/// `workshop.publish_prepare` 响应：暂存目录、zip、sha256 与合并后的 cogx-source.json。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishPrepareResult {
    /// 目标源标识。
    pub source_id: SourceId,
    /// 目标源名称。
    pub source_title: String,
    /// 插件标识。
    pub plugin_id: PluginId,
    /// 插件名。
    pub plugin_name: PluginName,
    /// 发布版本。
    pub version: String,
    /// Release tag。
    pub tag: String,
    /// Release 资产文件名。
    pub asset_name: String,
    /// 发布后的资产 URL。
    pub asset_url: String,
    /// 暂存目录绝对路径（位于 `~/.cogx_global/cache/publish/` 下）。
    pub staging_dir: String,
    /// zip 文件绝对路径。
    pub zip_path: String,
    /// zip 字节数。
    pub zip_size: u64,
    /// zip 的 sha256（64 位小写十六进制）。
    pub sha256: String,
    /// 合并后的完整 cogx-source.json 内容。
    pub source_json: String,
    /// 已合并的清单条目数量。
    pub entry_count: u64,
}

/// `workshop.publish_verify` 请求：验证发布是否成功。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishVerifyParams {
    /// 目标源标识。
    pub source_id: SourceId,
    /// 插件标识。
    pub plugin_id: PluginId,
    /// 预期版本。
    pub version: String,
    /// 预期 sha256。
    pub sha256: String,
}

/// `workshop.publish_verify` 响应。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishVerifyResult {
    /// 来源标识。
    pub source_id: SourceId,
    /// 清单中是否存在该插件条目。
    pub entry_found: bool,
    /// 版本是否一致。
    pub version_matches: bool,
    /// sha256 是否一致。
    pub sha256_matches: bool,
    /// Release 资产地址是否可访问。
    pub asset_reachable: bool,
    /// 清单中的版本。
    pub entry_version: Option<String>,
    /// 清单中的 sha256。
    pub entry_sha256: Option<String>,
}

/// `workshop.open_publish_dir` 请求：打开某次发布的暂存目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopOpenPublishDirParams {
    /// 目标源标识。
    pub source_id: SourceId,
    /// 插件标识。
    pub plugin_id: PluginId,
}

/// `workshop.open_plugin_code_dir` 请求：打开候选插件的代码目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopOpenPluginCodeDirParams {
    /// 工作区短 ID；仅工作区私有插件需要，挂载源插件为空。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 插件标识。
    pub plugin_id: PluginId,
}

/// 已登记 GitHub 源的列表视图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopGithubSourceView {
    /// 来源标识 `github-<32hex>`。
    pub source_id: SourceId,
    /// 源展示名称。
    pub title: String,
    /// 源简介。
    pub description: String,
    /// 源作者。
    pub author: String,
    /// 仓库 `owner/repo`。
    pub repo: String,
    /// 最近一次快照的条目数量。
    pub entry_count: u64,
    /// 清单里的更新时间。
    pub updated_at: Option<String>,
}

/// `workshop.github_sources` 请求。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopGithubSourcesParams {}

/// `workshop.github_sources` 响应：已登记 GitHub 源列表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopGithubSourceListResult {
    /// 已登记 GitHub 源。
    pub items: Vec<WorkshopGithubSourceView>,
}

/// `workshop.github_source_detail` 请求。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopGithubSourceDetailParams {
    /// 来源标识。
    pub source_id: SourceId,
}

/// GitHub 源清单条目的展示视图。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopGithubEntryView {
    /// 内容类型：`plugin` / `theme` / `ui`。
    pub kind: String,
    /// 内容名。
    pub id: PluginName,
    /// 展示标题。
    pub title: String,
    /// 简介。
    pub description: String,
    /// 版本。
    pub version: String,
    /// 包地址。
    pub url: String,
    /// sha256。
    pub sha256: String,
}

/// `workshop.github_source_detail` 响应：源基本信息和最新远程清单条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopGithubSourceDetailResult {
    /// 源基本信息。
    pub source: WorkshopGithubSourceView,
    /// 最新清单条目列表。
    pub entries: Vec<WorkshopGithubEntryView>,
}
