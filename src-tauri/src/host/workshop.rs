// 工坊发布宿主 API：拉取 GitHub 原始清单、生成建源内容、测试建源、打包发布与源插件安装升级。

use std::cmp::Ordering;
use std::sync::Arc;
use std::time::Duration;

use cogx_core::CogxError;
use cogx_core::contract::ErrorCode;
use cogx_core::contract::NoParams;
use cogx_core::contract::OkResult;
use cogx_core::contract::RemovedResult;
use cogx_core::contract::WorkshopCheckUpdatesParams;
use cogx_core::contract::WorkshopCheckUpdatesResult;
use cogx_core::contract::WorkshopGithubEntryView;
use cogx_core::contract::WorkshopGithubSourceDetailResult;
use cogx_core::contract::WorkshopGithubSourceIdParams;
use cogx_core::contract::WorkshopGithubSourceListResult;
use cogx_core::contract::WorkshopGithubSourceView;
use cogx_core::contract::WorkshopInstallPluginParams;
use cogx_core::contract::WorkshopOpenPublishDirParams;
use cogx_core::contract::WorkshopPluginIconResult;
use cogx_core::contract::WorkshopPluginTargetParams;
use cogx_core::contract::WorkshopPluginUpdateView;
use cogx_core::contract::WorkshopPublishAssetCheckParams;
use cogx_core::contract::WorkshopPublishAssetCheckResult;
use cogx_core::contract::WorkshopPublishManifestParams;
use cogx_core::contract::WorkshopPublishPrepareParams;
use cogx_core::contract::WorkshopSourcePrepareParams;
use cogx_core::contract::WorkshopSourceRefreshView;
use cogx_core::contract::WorkshopSourceRepoCheckResult;
use cogx_core::contract::WorkshopSourceRepoParams;
use cogx_core::github_source_id_for_repo;
use cogx_core::source_manifest::SourceManifest;
use cogx_core::source_manifest::compare_semver;
use serde_json::Value;

use super::result_value;
use crate::state::ServerState;

const GITHUB_RAW_BASE: &str = "https://raw.githubusercontent.com";
const MANIFEST_MAX_BYTES: usize = 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

// 构建 GitHub 原始文件访问客户端；仅公开仓库匿名访问，不携带 Token。
fn http_client() -> anyhow::Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("CogX")
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(|error| {
            CogxError::internal(format!("failed to build http client: {error}")).into()
        })
}

// 拼出仓库默认分支根目录 cogx-source.json 的原始访问地址。
fn manifest_url(repo: &str) -> String {
    format!("{GITHUB_RAW_BASE}/{repo}/HEAD/cogx-source.json")
}

// 读取仓库默认分支根目录 README.md；404 或读取失败返回 None，不阻断详情展示。
async fn fetch_readme_raw(repo: &str) -> Option<String> {
    let client = http_client().ok()?;
    for name in ["README.md", "readme.md"] {
        let url = format!("{GITHUB_RAW_BASE}/{repo}/HEAD/{name}");
        let response = client.get(&url).send().await.ok()?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            continue;
        }
        if !response.status().is_success() {
            return None;
        }
        let text = response.text().await.ok()?;
        if text.len() > MANIFEST_MAX_BYTES {
            return None;
        }
        return Some(text);
    }
    None
}

// 读取仓库默认分支根目录的 cogx-source.json；404 返回 None，其余非 2xx 转带地址与状态码的网络错误。
async fn fetch_manifest_raw(repo: &str) -> anyhow::Result<Option<String>> {
    let url = manifest_url(repo);
    let client = http_client()?;
    let response = client.get(&url).send().await.map_err(|error| {
        CogxError::new(ErrorCode::NetworkError, format!("无法获取 {url}：{error}"))
    })?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(CogxError::new(
            ErrorCode::NetworkError,
            format!("请求 {url} 返回 HTTP {}", response.status()),
        )
        .into());
    }
    let text = response.text().await.map_err(|error| {
        CogxError::new(
            ErrorCode::NetworkError,
            format!("读取 {url} 响应失败：{error}"),
        )
    })?;
    if text.len() > MANIFEST_MAX_BYTES {
        return Err(
            CogxError::new(ErrorCode::TooLarge, format!("{url} 内容超过 1 MB 上限")).into(),
        );
    }
    Ok(Some(text))
}

// 把清单解析错误包装成包含访问地址的诊断信息。
fn parse_manifest_with_source(raw: &str, repo: &str) -> anyhow::Result<SourceManifest> {
    let url = manifest_url(repo);
    SourceManifest::parse(raw).map_err(|error| {
        CogxError::invalid_argument(format!("cogx-source.json 校验失败（{url}）：{error}")).into()
    })
}

// 用已校验的清单构造测试结果视图（不落盘登记）；清单缺标题时回退仓库名。
fn source_result_from_manifest(
    source_id: cogx_core::contract::SourceId,
    repo: &str,
    manifest: &SourceManifest,
) -> cogx_core::contract::WorkshopSourceTestResult {
    let title = if manifest.title.trim().is_empty() {
        repo.to_string()
    } else {
        manifest.title.clone()
    };
    cogx_core::contract::WorkshopSourceTestResult {
        source_id,
        repo: repo.to_string(),
        title,
        description: manifest.description.clone(),
        author: manifest.author.clone(),
        entry_count: manifest.list.len() as u64,
        updated_at: manifest.updated_at.clone(),
    }
}

// 拉取仓库 cogx-source.json；404 时按调用场景给出诊断提示，其它错误直接返回。
async fn fetch_manifest_required(repo: &str, missing_hint: &str) -> anyhow::Result<String> {
    let Some(raw) = fetch_manifest_raw(repo).await? else {
        let url = manifest_url(repo);
        return Err(
            CogxError::not_found(format!("未找到 {url}（HTTP 404）：{missing_hint}")).into(),
        );
    };
    Ok(raw)
}

// 校验 GitHub 仓库地址存在且为公开可访问仓库；不存在、私有或无权限时返回明确中文错误。
async fn ensure_github_repo_accessible(repo: &str) -> anyhow::Result<()> {
    let url = format!("https://github.com/{repo}");
    let client = http_client()?;
    let response = client.head(&url).send().await.map_err(|error| {
        CogxError::new(
            ErrorCode::NetworkError,
            format!("无法校验仓库 {url}：{error}"),
        )
    })?;
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }
    if status == reqwest::StatusCode::NOT_FOUND
        || status == reqwest::StatusCode::FORBIDDEN
        || status == reqwest::StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS
    {
        return Err(
            CogxError::not_found(format!("GitHub 仓库不存在或不是公开仓库：{repo}")).into(),
        );
    }
    Err(CogxError::new(
        ErrorCode::NetworkError,
        format!("校验仓库 {url} 返回 HTTP {status}"),
    )
    .into())
}

// 检查 Release 资产地址是否可访问；不整包下载，只请求首个字节。
async fn asset_reachable(url: &str) -> bool {
    let Ok(client) = http_client() else {
        return false;
    };
    let response = client
        .get(url)
        .header(reqwest::header::RANGE, "bytes=0-0")
        .send()
        .await;
    match response {
        Ok(value) => {
            value.status().is_success() || value.status() == reqwest::StatusCode::PARTIAL_CONTENT
        }
        Err(_) => false,
    }
}

/// 列出已登记 GitHub 发布源与全部本地可发布插件候选。
pub(super) async fn handle_workshop_publish_view(
    state: &Arc<ServerState>,
    _parsed: NoParams,
) -> anyhow::Result<Value> {
    let view = state.core.call(|core| core.publish_view()).await??;
    result_value(view)
}

/// 校验仓库地址是否存在且公开，并检查默认分支根目录是否已有 cogx-source.json。
pub(super) async fn handle_workshop_source_check_repo(
    _state: &Arc<ServerState>,
    parsed: WorkshopSourceRepoParams,
) -> anyhow::Result<Value> {
    let (repo, source_id) = github_source_id_for_repo(&parsed.repo)?;
    ensure_github_repo_accessible(&repo).await?;
    let existing = fetch_manifest_raw(&repo).await?;
    if let Some(raw) = existing {
        let manifest = parse_manifest_with_source(&raw, &repo)?;
        return result_value(WorkshopSourceRepoCheckResult {
            source_id,
            repo,
            has_manifest: true,
            title: manifest.title.clone(),
            description: manifest.description.clone(),
            author: manifest.author.clone(),
            entry_count: manifest.list.len() as u64,
            updated_at: manifest.updated_at.clone(),
            source_json: Some(manifest.to_json_string()?),
        });
    }
    result_value(WorkshopSourceRepoCheckResult {
        source_id,
        repo,
        has_manifest: false,
        title: String::new(),
        description: String::new(),
        author: String::new(),
        entry_count: 0,
        updated_at: None,
        source_json: None,
    })
}

/// 用默认浏览器打开 GitHub 新建仓库页面。
pub(super) async fn handle_workshop_open_github_new_repo(
    state: &Arc<ServerState>,
    _parsed: NoParams,
) -> anyhow::Result<Value> {
    crate::platform::opener::open_external_url(
        state.app_handle.as_ref(),
        "https://github.com/new",
    )?;
    result_value(OkResult { ok: true })
}

/// 用默认浏览器打开任意 GitHub 仓库主页；仓库地址经统一规则归一化后再拼接。
pub(super) async fn handle_workshop_open_github_repo(
    state: &Arc<ServerState>,
    parsed: WorkshopSourceRepoParams,
) -> anyhow::Result<Value> {
    let (repo, _) = github_source_id_for_repo(&parsed.repo)?;
    let url = format!("https://github.com/{repo}");
    crate::platform::opener::open_external_url(state.app_handle.as_ref(), &url)?;
    result_value(OkResult { ok: true })
}

/// 生成 GitHub 建源指引内容：已有 cogx-source.json 则原样校验返回，否则按表单字段生成空清单。
pub(super) async fn handle_workshop_source_prepare(
    _state: &Arc<ServerState>,
    parsed: WorkshopSourcePrepareParams,
) -> anyhow::Result<Value> {
    let title = parsed.title.trim();
    if title.is_empty() {
        return Err(CogxError::invalid_argument("请填写源名称").into());
    }
    let (repo, source_id) = github_source_id_for_repo(&parsed.repo)?;
    ensure_github_repo_accessible(&repo).await?;
    let existing = fetch_manifest_raw(&repo).await?;
    if let Some(raw) = existing {
        let manifest = parse_manifest_with_source(&raw, &repo)?;
        let source_json = manifest.to_json_string()?;
        return result_value(cogx_core::contract::WorkshopSourcePrepareResult {
            source_id,
            repo,
            has_existing: true,
            source_json,
            title: manifest.title.clone(),
            description: manifest.description.clone(),
            author: manifest.author.clone(),
            entry_count: manifest.list.len() as u64,
        });
    }
    let (_, timestamp) = cogx_core::time::format_timestamp(std::time::SystemTime::now());
    let manifest = SourceManifest::new_initial(
        title,
        parsed.description.trim(),
        parsed.author.trim(),
        &timestamp,
    );
    result_value(cogx_core::contract::WorkshopSourcePrepareResult {
        source_id,
        repo,
        has_existing: false,
        source_json: manifest.to_json_string()?,
        title: title.to_string(),
        description: parsed.description.trim().to_string(),
        author: parsed.author.trim().to_string(),
        entry_count: 0,
    })
}

/// 测试 GitHub 源是否已建立成功：只拉取并校验清单，不落盘登记。
pub(super) async fn handle_workshop_source_test(
    state: &Arc<ServerState>,
    parsed: WorkshopSourceRepoParams,
) -> anyhow::Result<Value> {
    let (repo, source_id) = github_source_id_for_repo(&parsed.repo)?;
    let raw = fetch_manifest_required(
        &repo,
        "请确认仓库是公开仓库，且默认分支根目录已提交 cogx-source.json",
    )
    .await?;
    let manifest = parse_manifest_with_source(&raw, &repo)?;
    state.logger().log_system(
        "info",
        None,
        None,
        "workshop.source",
        "TESTED",
        Some(
            format!(
                "source={} repo={} entries={}",
                source_id.as_str(),
                repo,
                manifest.list.len()
            )
            .as_str(),
        ),
    );
    result_value(source_result_from_manifest(source_id, &repo, &manifest))
}

/// 登记已建立并校验通过的 GitHub 源：写入来源记录并加入工坊源列表。
pub(super) async fn handle_workshop_source_register(
    state: &Arc<ServerState>,
    parsed: WorkshopSourceRepoParams,
) -> anyhow::Result<Value> {
    let (repo, source_id) = github_source_id_for_repo(&parsed.repo)?;
    let raw = fetch_manifest_required(
        &repo,
        "请确认仓库是公开仓库，且默认分支根目录已提交 cogx-source.json",
    )
    .await?;
    let manifest = parse_manifest_with_source(&raw, &repo)?;
    let source_id_for_log = source_id.as_str().to_string();
    let repo_for_log = repo.clone();
    let result = state
        .core
        .call(move |core| core.register_github_source(&source_id, &repo, &manifest))
        .await??;
    state.logger().log_system(
        "info",
        None,
        None,
        "workshop.source",
        "REGISTERED",
        Some(
            format!(
                "source={} repo={} entries={}",
                source_id_for_log, repo_for_log, result.entry_count
            )
            .as_str(),
        ),
    );
    result_value(result)
}

/// 生成一个或多个插件包并写入该源共用暂存目录（目录内只保留 zip）。
pub(super) async fn handle_workshop_publish_prepare(
    state: &Arc<ServerState>,
    parsed: WorkshopPublishPrepareParams,
) -> anyhow::Result<Value> {
    let plugins: Vec<(
        Option<cogx_core::contract::WorkspaceId>,
        cogx_core::contract::PluginId,
    )> = parsed
        .plugins
        .into_iter()
        .map(|item| (item.workspace_id, item.plugin_id))
        .collect();
    let source_id = parsed.source_id;
    let result = state
        .core
        .call(move |core| core.prepare_publish(&source_id, &plugins))
        .await??;
    state.logger().log_system(
        "info",
        None,
        None,
        "workshop.publish",
        "PREPARED",
        Some(
            format!(
                "source={} packages={} tag={}",
                result.source_id.as_str(),
                result.packages.len(),
                result.release_tag
            )
            .as_str(),
        ),
    );
    result_value(result)
}

/// 检测用户填写的插件包下载地址是否可访问；只接受 https 完整地址。
pub(super) async fn handle_workshop_publish_check_asset(
    _state: &Arc<ServerState>,
    parsed: WorkshopPublishAssetCheckParams,
) -> anyhow::Result<Value> {
    let url = parsed.url.trim();
    if !url.starts_with("https://") {
        return Err(
            CogxError::invalid_argument("插件包下载地址必须是 https 开头的完整地址").into(),
        );
    }
    let parsed_url = reqwest::Url::parse(url)
        .map_err(|error| CogxError::invalid_argument(format!("插件包下载地址格式无效：{error}")))?;
    if parsed_url.host_str().is_none() {
        return Err(CogxError::invalid_argument("插件包下载地址缺少主机名").into());
    }
    let reachable = asset_reachable(url).await;
    result_value(WorkshopPublishAssetCheckResult { reachable })
}

/// 按最终下载地址刷新本地 cogx-source.json，并写回各插件包暂存目录。
pub(super) async fn handle_workshop_publish_manifest(
    state: &Arc<ServerState>,
    parsed: WorkshopPublishManifestParams,
) -> anyhow::Result<Value> {
    let source_id = parsed.source_id.clone();
    let record = state
        .core
        .call(move |core| {
            core.mount_sources()
                .github_source(&source_id)
                .ok_or_else(|| CogxError::not_found("github source not found"))
        })
        .await??;
    let raw = fetch_manifest_required(
        &record.repo,
        "目标源还没有 cogx-source.json，请先完成「创建一个插件源」",
    )
    .await?;
    let packages: Vec<(
        Option<cogx_core::contract::WorkspaceId>,
        cogx_core::contract::PluginId,
        String,
    )> = parsed
        .packages
        .into_iter()
        .map(|item| (item.workspace_id, item.plugin_id, item.asset_url))
        .collect();
    let package_count = packages.len();
    let source_id = parsed.source_id;
    let log_source_id = source_id.as_str().to_string();
    let result = state
        .core
        .call(move |core| core.publish_manifest_with_urls(&source_id, &packages, &raw))
        .await??;
    state.logger().log_system(
        "info",
        None,
        None,
        "workshop.publish",
        "MANIFEST_BUILT",
        Some(
            format!(
                "source={} packages={} entries={}",
                log_source_id, package_count, result.entry_count
            )
            .as_str(),
        ),
    );
    result_value(result)
}

/// 在系统文件管理器中打开发布暂存目录。
pub(super) async fn handle_workshop_open_publish_dir(
    state: &Arc<ServerState>,
    parsed: WorkshopOpenPublishDirParams,
) -> anyhow::Result<Value> {
    let source_id = parsed.source_id;
    let directory = state
        .core
        .call(move |core| core.publish_staging_dir(&source_id))
        .await??;
    if !directory.is_dir() {
        return Err(CogxError::not_found("插件包暂存目录不存在，请先生成插件包").into());
    }
    crate::platform::opener::open_directory(state.app_handle.as_ref(), &directory)?;
    result_value(OkResult { ok: true })
}

/// 在系统文件管理器中打开发布候选插件的代码目录（支持工作区私有插件与挂载源插件）。
pub(super) async fn handle_workshop_open_plugin_code_dir(
    state: &Arc<ServerState>,
    parsed: WorkshopPluginTargetParams,
) -> anyhow::Result<Value> {
    let workspace_id = parsed.workspace_id;
    let plugin_id = parsed.plugin_id;
    let directory = state
        .core
        .call(move |core| core.publish_plugin_code_directory(workspace_id.as_ref(), &plugin_id))
        .await??;
    crate::platform::opener::open_directory(state.app_handle.as_ref(), &directory)?;
    result_value(OkResult { ok: true })
}

/// 读取发布候选插件的图标缩略图 data URL；图标缺失或非法时返回 null。
pub(super) async fn handle_workshop_plugin_icon(
    state: &Arc<ServerState>,
    parsed: WorkshopPluginTargetParams,
) -> anyhow::Result<Value> {
    let workspace_id = parsed.workspace_id;
    let plugin_id = parsed.plugin_id;
    let data_url = state
        .core
        .call(move |core| core.publish_plugin_icon_data_url(workspace_id.as_ref(), &plugin_id))
        .await??;
    result_value(WorkshopPluginIconResult { data_url })
}

/// 用系统「打开方式」打开发布候选插件的 index.html，方便用户选择编辑器修改源码。
pub(super) async fn handle_workshop_open_plugin_index(
    state: &Arc<ServerState>,
    parsed: WorkshopPluginTargetParams,
) -> anyhow::Result<Value> {
    let workspace_id = parsed.workspace_id;
    let plugin_id = parsed.plugin_id;
    let index_path = state
        .core
        .call(move |core| core.publish_plugin_index_file(workspace_id.as_ref(), &plugin_id))
        .await??;
    crate::platform::opener::open_file_with_dialog(state.app_handle.as_ref(), &index_path)?;
    result_value(OkResult { ok: true })
}

/// 补齐缺少条目明细的 GitHub 源快照：拉取远程清单并刷新记录，失败时静默跳过下次再试。
pub(super) async fn refresh_stale_github_sources(state: &Arc<ServerState>) {
    let stale = state
        .core
        .call(|core| Ok::<_, anyhow::Error>(core.mount_sources().github_sources_missing_entries()))
        .await;
    let Ok(Ok(items)) = stale else {
        return;
    };
    for (source_id, repo) in items {
        // 插件列表属于交互路径，补齐快照最多等待 6 秒，超时直接跳过避免卡住列表刷新。
        let Ok(Ok(Some(raw))) =
            tokio::time::timeout(Duration::from_secs(6), fetch_manifest_raw(&repo)).await
        else {
            continue;
        };
        let Ok(manifest) = parse_manifest_with_source(&raw, &repo) else {
            continue;
        };
        let source = source_id.clone();
        let repo_text = repo.clone();
        let _ = state
            .core
            .call(move |core| core.register_github_source(&source, &repo_text, &manifest))
            .await;
    }
}

/// 列出已登记的 GitHub 源，供工坊侧栏与 GitHub 源页展示。
pub(super) async fn handle_workshop_github_sources(
    state: &Arc<ServerState>,
    _parsed: NoParams,
) -> anyhow::Result<Value> {
    let items = state
        .core
        .call(|core| Ok::<_, anyhow::Error>(core.github_sources_view()))
        .await??;
    result_value(WorkshopGithubSourceListResult { items })
}

/// 取消登记已登记的 GitHub 源：只删除本地登记记录，不动远程仓库与本地产物。
pub(super) async fn handle_workshop_source_unregister(
    state: &Arc<ServerState>,
    parsed: WorkshopGithubSourceIdParams,
) -> anyhow::Result<Value> {
    let source_id = parsed.source_id;
    let log_id = source_id.as_str().to_string();
    let removed = state
        .core
        .call(move |core| core.mount_sources().remove_github_source(&source_id))
        .await??;
    state.logger().log_system(
        "info",
        None,
        None,
        "workshop.source",
        "UNREGISTERED",
        Some(format!("source={log_id} removed={removed}").as_str()),
    );
    result_value(RemovedResult { removed })
}

/// 用系统默认浏览器打开发布源仓库的 Releases 页面。
pub(super) async fn handle_workshop_open_source_releases(
    state: &Arc<ServerState>,
    parsed: WorkshopGithubSourceIdParams,
) -> anyhow::Result<Value> {
    let source_id = parsed.source_id;
    let record = state
        .core
        .call(move |core| {
            core.mount_sources()
                .github_source(&source_id)
                .ok_or_else(|| CogxError::not_found("github source not found"))
        })
        .await??;
    let url = format!("https://github.com/{}/releases", record.repo);
    crate::platform::opener::open_external_url(state.app_handle.as_ref(), &url)?;
    result_value(OkResult { ok: true })
}

/// 用系统默认浏览器打开发布源仓库主页。
pub(super) async fn handle_workshop_open_source_repo(
    state: &Arc<ServerState>,
    parsed: WorkshopGithubSourceIdParams,
) -> anyhow::Result<Value> {
    let source_id = parsed.source_id;
    let record = state
        .core
        .call(move |core| {
            core.mount_sources()
                .github_source(&source_id)
                .ok_or_else(|| CogxError::not_found("github source not found"))
        })
        .await??;
    let url = format!("https://github.com/{}", record.repo);
    crate::platform::opener::open_external_url(state.app_handle.as_ref(), &url)?;
    result_value(OkResult { ok: true })
}

/// 从已登记 GitHub 源下载插件包，校验 sha256 后安装到缓存并添加到工作区。
pub(super) async fn handle_workshop_install_plugin(
    state: &Arc<ServerState>,
    parsed: WorkshopInstallPluginParams,
) -> anyhow::Result<Value> {
    let source_id = parsed.source_id.clone();
    let record = state
        .core
        .call(move |core| {
            core.mount_sources()
                .github_source(&source_id)
                .ok_or_else(|| CogxError::not_found("github source not found"))
        })
        .await??;
    let raw = fetch_manifest_required(&record.repo, "请确认已提交 cogx-source.json 到仓库默认分支")
        .await?;
    let manifest = parse_manifest_with_source(&raw, &record.repo)?;
    let plugin_name = parsed.plugin_name;
    let mut selected: Option<cogx_core::source_manifest::SourceManifestEntry> = None;
    for entry in manifest.list {
        if entry.kind == "plugin" && entry.id == plugin_name {
            selected = Some(entry);
            break;
        }
    }
    let entry = selected.ok_or_else(|| CogxError::not_found("源清单里找不到该插件"))?;
    let url = if entry.url.starts_with("https://") {
        entry.url.clone()
    } else {
        format!(
            "https://raw.githubusercontent.com/{}/HEAD/{}",
            record.repo, entry.url
        )
    };
    let client = http_client()?;
    let response = client.get(&url).send().await.map_err(|error| {
        CogxError::new(ErrorCode::NetworkError, format!("下载插件包失败：{error}"))
    })?;
    if !response.status().is_success() {
        return Err(CogxError::new(
            ErrorCode::NetworkError,
            format!("下载插件包失败：HTTP {}", response.status()),
        )
        .into());
    }
    let bytes = response.bytes().await.map_err(|error| {
        CogxError::new(ErrorCode::NetworkError, format!("读取插件包失败：{error}"))
    })?;
    if !entry.sha256.is_empty() {
        let actual = cogx_core::publish::sha256_hex(&bytes);
        if actual != entry.sha256.to_ascii_lowercase() {
            return Err(CogxError::invalid_argument("插件包 sha256 校验失败").into());
        }
    }
    let workspace_id = parsed.workspace_id;
    let source_id = parsed.source_id;
    let view = state
        .core
        .call(move |core| {
            core.install_github_plugin(&workspace_id, &source_id, &plugin_name, &bytes)
        })
        .await??;
    result_value(view)
}

/// 刷新全部已登记 GitHub 源清单并检查工作区已安装源插件是否有新版本。
pub(super) async fn handle_workshop_check_updates(
    state: &Arc<ServerState>,
    parsed: WorkshopCheckUpdatesParams,
) -> anyhow::Result<Value> {
    let sources = state
        .core
        .call(|core| Ok::<_, anyhow::Error>(core.mount_sources().github_sources()))
        .await??;
    let mut statuses: Vec<WorkshopSourceRefreshView> = Vec::new();
    for (source_id, record) in sources {
        let fallback_title = if record.title.trim().is_empty() {
            record.repo.clone()
        } else {
            record.title.trim().to_string()
        };
        let raw = match fetch_manifest_raw(&record.repo).await {
            Ok(Some(value)) => value,
            Ok(None) => {
                statuses.push(WorkshopSourceRefreshView {
                    source_id,
                    title: fallback_title,
                    ok: false,
                    error: Some(format!(
                        "未找到 cogx-source.json：{}",
                        manifest_url(&record.repo)
                    )),
                });
                continue;
            }
            Err(error) => {
                statuses.push(WorkshopSourceRefreshView {
                    source_id,
                    title: fallback_title,
                    ok: false,
                    error: Some(error.to_string()),
                });
                continue;
            }
        };
        let manifest = match parse_manifest_with_source(&raw, &record.repo) {
            Ok(value) => value,
            Err(error) => {
                statuses.push(WorkshopSourceRefreshView {
                    source_id,
                    title: fallback_title,
                    ok: false,
                    error: Some(error.to_string()),
                });
                continue;
            }
        };
        let source_for_register = source_id.clone();
        let repo_for_register = record.repo.clone();
        let manifest_for_register = manifest.clone();
        let registered = state
            .core
            .call(move |core| {
                core.register_github_source(
                    &source_for_register,
                    &repo_for_register,
                    &manifest_for_register,
                )
            })
            .await;
        let (ok, title, error) = match registered {
            Ok(Ok(result)) => (true, result.title, None),
            Ok(Err(value)) => (false, fallback_title, Some(value.to_string())),
            Err(value) => (false, fallback_title, Some(value.to_string())),
        };
        statuses.push(WorkshopSourceRefreshView {
            source_id,
            title,
            ok,
            error,
        });
    }

    let workspace_id = parsed.workspace_id;
    let items = state
        .core
        .call(move |core| {
            let plugins = core.list_plugins(&workspace_id)?;
            let mut updates: Vec<WorkshopPluginUpdateView> = Vec::new();
            for plugin in plugins {
                if !plugin.installed || !plugin.source.is_github() {
                    continue;
                }
                let Some(record) = core.mount_sources().github_source(&plugin.source) else {
                    continue;
                };
                let plugin_name_text = plugin.plugin_name.as_str();
                let Some(entry) = record
                    .entries
                    .iter()
                    .find(|item| item.kind == "plugin" && item.id == plugin_name_text)
                else {
                    continue;
                };
                let installed_version = plugin
                    .meta
                    .as_ref()
                    .map(|meta| meta.version.clone())
                    .unwrap_or_default();
                if !matches!(
                    compare_semver(&entry.version, &installed_version),
                    Some(Ordering::Greater)
                ) {
                    continue;
                }
                let title = match &plugin.meta {
                    Some(meta) if !meta.title.trim().is_empty() => meta.title.clone(),
                    _ if !entry.title.trim().is_empty() => entry.title.clone(),
                    _ => plugin_name_text.to_string(),
                };
                let description = match &plugin.meta {
                    Some(meta) if !meta.description.is_empty() => meta.description.clone(),
                    _ => entry.description.clone(),
                };
                let keywords = match &plugin.meta {
                    Some(meta) if !meta.keywords.is_empty() => meta.keywords.clone(),
                    _ => entry.keywords.clone(),
                };
                let source_title = if record.title.trim().is_empty() {
                    record.repo.clone()
                } else {
                    record.title.trim().to_string()
                };
                updates.push(WorkshopPluginUpdateView {
                    source_id: plugin.source.clone(),
                    source_title,
                    plugin_id: plugin.plugin_id.clone(),
                    plugin_name: plugin.plugin_name.clone(),
                    title,
                    installed_version,
                    latest_version: entry.version.clone(),
                    description,
                    keywords,
                });
            }
            Ok::<_, anyhow::Error>(updates)
        })
        .await??;
    result_value(WorkshopCheckUpdatesResult {
        items,
        sources: statuses,
    })
}

/// 卸载已安装的 GitHub 源插件：删除本机源缓存代码与工作区登记，保留数据、配置与授权。
pub(super) async fn handle_workshop_uninstall_plugin(
    state: &Arc<ServerState>,
    parsed: WorkshopInstallPluginParams,
) -> anyhow::Result<Value> {
    let workspace_id = parsed.workspace_id;
    let source_id = parsed.source_id;
    let plugin_name = parsed.plugin_name;
    let removed = state
        .core
        .call(move |core| core.uninstall_github_plugin(&workspace_id, &source_id, &plugin_name))
        .await??;
    result_value(RemovedResult { removed })
}

/// 读取 GitHub 源最新远程清单，作为源详情页展示并刷新本地快照。
pub(super) async fn handle_workshop_github_source_detail(
    state: &Arc<ServerState>,
    parsed: WorkshopGithubSourceIdParams,
) -> anyhow::Result<Value> {
    let source_id = parsed.source_id;
    let record = {
        let lookup = source_id.clone();
        state
            .core
            .call(move |core| {
                core.mount_sources()
                    .github_source(&lookup)
                    .ok_or_else(|| CogxError::not_found("github source not found"))
            })
            .await??
    };
    let raw = fetch_manifest_required(&record.repo, "请确认已提交 cogx-source.json 到仓库默认分支")
        .await?;
    let manifest = parse_manifest_with_source(&raw, &record.repo)?;
    let source_for_register = source_id.clone();
    let repo_for_register = record.repo.clone();
    let manifest_for_register = manifest.clone();
    state
        .core
        .call(move |core| {
            core.register_github_source(
                &source_for_register,
                &repo_for_register,
                &manifest_for_register,
            )
        })
        .await??;
    let entries: Vec<WorkshopGithubEntryView> = manifest
        .list
        .iter()
        .map(|entry| WorkshopGithubEntryView {
            kind: entry.kind.clone(),
            id: entry.id.clone(),
            title: entry.title.clone(),
            description: entry.description.clone(),
            version: entry.version.clone(),
            url: entry.url.clone(),
            sha256: entry.sha256.clone(),
            keywords: entry.keywords.clone(),
        })
        .collect();
    let readme = fetch_readme_raw(&record.repo).await;
    let source = WorkshopGithubSourceView {
        source_id,
        title: manifest.title.clone(),
        description: manifest.description.clone(),
        author: manifest.author.clone(),
        repo: record.repo,
        entry_count: entries.len() as u64,
        updated_at: manifest.updated_at.clone(),
    };
    result_value(WorkshopGithubSourceDetailResult {
        source,
        entries,
        readme,
    })
}
