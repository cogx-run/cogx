//! CogX 工坊发布流程的契约类型：发布视图、建源测试、插件包生成与 manifest 提交结果。

use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

use crate::contract::identifiers::PluginId;
use crate::contract::identifiers::PluginName;
use crate::contract::identifiers::SourceId;
use crate::contract::identifiers::WorkspaceId;

/// 可选的发布目标源选项：仅包含已登记的 GitHub 源。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopSourceOption {
    /// 来源标识。
    pub source_id: SourceId,
    /// 展示名称。
    pub title: String,
    /// GitHub 仓库全名 `owner/repo`。
    pub repo: String,
    /// 源清单条目数量。
    pub entry_count: u64,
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
    /// 插件代码目录绝对路径。
    pub code_directory: String,
    /// 所属开发源标识。
    pub source_id: SourceId,
    /// 所属开发源展示名。
    pub source_title: String,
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

/// `workshop.publish_view` 响应：已登记 GitHub 源与全部工作区私有插件、挂载源插件候选。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishViewResult {
    /// 已登记的 GitHub 发布源。
    pub sources: Vec<WorkshopSourceOption>,
    /// 全部工作区私有插件与挂载源插件候选。
    pub candidates: Vec<WorkshopPublishCandidate>,
}

/// `workshop.source_prepare` 请求：生成建源指引用的 cogx-source.json 内容。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, TS)]
#[ts(export)]
pub struct WorkshopSourcePrepareParams {
    /// GitHub 仓库地址（`owner/repo` 或仓库链接）。
    pub repo: String,
    /// 源名称；必填。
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

/// `workshop.publish_prepare` 请求：生成一个或多个插件包并合并本地源清单。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishPrepareParams {
    /// 发布目标 GitHub 源标识。
    pub source_id: SourceId,
    /// 要发布的本地插件列表，可一次选择多个。
    pub plugins: Vec<WorkshopPluginTargetParams>,
}

/// 单个已生成的插件包信息。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishPackage {
    /// 工作区短 ID；仅工作区私有插件有值。
    pub workspace_id: Option<WorkspaceId>,
    /// 插件标识。
    pub plugin_id: PluginId,
    /// 插件名。
    pub plugin_name: PluginName,
    /// 插件标题。
    pub title: String,
    /// 发布版本。
    pub version: String,
    /// Release 资产文件名。
    pub asset_name: String,
    /// 默认预期的资产下载地址。
    pub asset_url: String,
    /// zip 文件绝对路径。
    pub zip_path: String,
    /// zip 字节数。
    pub zip_size: u64,
    /// zip 的 sha256（64 位小写十六进制）。
    pub sha256: String,
}

/// `workshop.publish_prepare` 响应：本次 Release 信息、多个插件包与其共用目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishPrepareResult {
    /// 目标源标识。
    pub source_id: SourceId,
    /// 目标源名称。
    pub source_title: String,
    /// 本次 Release 的 Tag；可直接复制粘贴到 GitHub「Create new tag」。
    pub release_tag: String,
    /// 本次 Release 的标题；可直接复制粘贴到 GitHub「Release title」。
    pub release_title: String,
    /// 本次生成的插件包列表。
    pub packages: Vec<WorkshopPublishPackage>,
    /// 本次发布共用的暂存目录绝对路径（位于 `~/.cogx_global/cache/publish/` 下），目录内只有本次生成的 zip 插件包。
    pub staging_dir: String,
}

/// `workshop.publish_manifest` 请求：按用户填写并检测通过的下载地址刷新本地 cogx-source.json。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishManifestParams {
    /// 目标源标识。
    pub source_id: SourceId,
    /// 本次发布插件包及其最终下载地址。
    pub packages: Vec<WorkshopPublishManifestPackage>,
}

/// 插件包最终下载地址项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishManifestPackage {
    /// 工作区短 ID；仅工作区私有插件需要。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 插件标识。
    pub plugin_id: PluginId,
    /// 用户填写并检测通过的 zip 下载地址。
    pub asset_url: String,
}

/// `workshop.publish_manifest` 响应：更新后的 cogx-source.json 与条目数量。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishManifestResult {
    /// 合并后的完整 cogx-source.json 内容。
    pub source_json: String,
    /// 已合并的清单条目数量。
    pub entry_count: u64,
}

/// `workshop.publish_check_asset` 请求：检测用户填写的 zip 下载地址是否可访问。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishAssetCheckParams {
    /// 待检测的 zip 下载地址。
    pub url: String,
}

/// `workshop.publish_check_asset` 响应：地址是否可访问。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPublishAssetCheckResult {
    /// 地址是否可访问。
    pub reachable: bool,
}

/// `workshop.open_publish_dir` 请求：打开该发布源共用的插件包暂存目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopOpenPublishDirParams {
    /// 目标源标识。
    pub source_id: SourceId,
}

/// 工坊发布候选插件定位参数：工作区私有插件带 `workspace_id`，挂载源插件为空。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPluginTargetParams {
    /// 工作区短 ID；仅工作区私有插件需要，挂载源插件为空。
    #[serde(default)]
    pub workspace_id: Option<WorkspaceId>,
    /// 插件标识。
    pub plugin_id: PluginId,
}

/// `workshop.plugin_icon` 响应：发布候选插件图标缩略图 data URL。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPluginIconResult {
    /// 图标 data URL；未声明、路径非法或不可读取时为空。
    pub data_url: Option<String>,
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

/// `workshop.github_sources` 响应：已登记 GitHub 源列表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopGithubSourceListResult {
    /// 已登记 GitHub 源。
    pub items: Vec<WorkshopGithubSourceView>,
}

/// 已登记 GitHub 源的单源定位参数。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopGithubSourceIdParams {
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
    /// 关键词。
    #[serde(default)]
    pub keywords: Vec<String>,
}

/// `workshop.github_source_detail` 响应：源基本信息、最新远程清单条目与仓库 README。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopGithubSourceDetailResult {
    /// 源基本信息。
    pub source: WorkshopGithubSourceView,
    /// 最新清单条目列表。
    pub entries: Vec<WorkshopGithubEntryView>,
    /// 仓库默认分支根目录 README.md 原始 Markdown；缺失或读取失败为空。
    pub readme: Option<String>,
}

/// `workshop.source_check_repo` 响应：仓库地址校验与 cogx-source.json 是否存在。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopSourceRepoCheckResult {
    /// 归一化仓库对应的来源标识。
    pub source_id: SourceId,
    /// 归一化仓库 `owner/repo`。
    pub repo: String,
    /// 仓库默认分支根目录是否已存在 cogx-source.json。
    pub has_manifest: bool,
    /// 已有清单标题；不存在时为空。
    pub title: String,
    /// 已有清单简介；不存在时为空。
    pub description: String,
    /// 已有清单作者；不存在时为空。
    pub author: String,
    /// 已有清单条目数量。
    pub entry_count: u64,
    /// 已有清单更新时间。
    pub updated_at: Option<String>,
    /// 已有清单规范化后的完整 JSON；不存在时为空。
    pub source_json: Option<String>,
}

/// `workshop.install_plugin` 请求：从已登记 GitHub 源安装或更新插件并添加到工作区。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopInstallPluginParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
    /// 已登记的 GitHub 源标识。
    pub source_id: SourceId,
    /// 源清单里的插件名。
    pub plugin_name: PluginName,
}

/// `workshop.check_updates` 请求：检查工作区已安装 GitHub 源插件是否有新版本。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopCheckUpdatesParams {
    /// 目标工作区短 ID。
    pub workspace_id: WorkspaceId,
}

/// 可更新的 GitHub 源插件条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopPluginUpdateView {
    /// 来源标识。
    pub source_id: SourceId,
    /// 源展示名称。
    pub source_title: String,
    /// 插件标识。
    pub plugin_id: PluginId,
    /// 插件名。
    pub plugin_name: PluginName,
    /// 插件展示标题。
    pub title: String,
    /// 本机已安装版本。
    pub installed_version: String,
    /// 源清单最新版本。
    pub latest_version: String,
    /// 最新版本简介。
    pub description: String,
    /// 最新版本关键词。
    pub keywords: Vec<String>,
}

/// 单个 GitHub 源在检查更新时的清单刷新状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopSourceRefreshView {
    /// 来源标识。
    pub source_id: SourceId,
    /// 源展示名称。
    pub title: String,
    /// 远程清单是否成功拉取并刷新快照。
    pub ok: bool,
    /// 失败原因；成功时为空。
    pub error: Option<String>,
}

/// `workshop.check_updates` 响应：可更新插件列表与各源刷新状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct WorkshopCheckUpdatesResult {
    /// 有新版本可更新的已安装插件。
    pub items: Vec<WorkshopPluginUpdateView>,
    /// 各 GitHub 源清单刷新状态。
    pub sources: Vec<WorkshopSourceRefreshView>,
}
